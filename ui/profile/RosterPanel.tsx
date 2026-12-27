//! Owned roster list, character detail, artifact slots and preset editor.

import { Text, View, effect, signal, untracked, windowSize, type Signal, type ViewRef } from "nsh";
import { List, Scroll } from "nsh";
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
  FormRow,
  Hairline,
  Icon,
  IconButton,
  LoadingNote,
  NoticeBanner,
  PillBadge,
  PropertyRow,
  QuietLink,
  SelectControl,
  SelectableButton,
  StatusDot,
  TextInput,
  ToggleSwitch,
} from "../design/components";
import { ICON_CHEVRON_RIGHT, ICON_REFRESH } from "../design/icons";
import {
  RADIUS_CONTROL,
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
  DetailField,
  ELEMENT_OPTIONS,
  ElementGlyph,
  Labeled,
  ProfileAvatar,
  ProfileIcon,
  ProfileItemImage,
  ProfileNestedCard,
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
  { value: "level", label: "等级从高到低" },
  { value: "rarity", label: "稀有度从高到低" },
  { value: "constellation", label: "命座从高到低" },
  { value: "name", label: "名称排序" },
] as const;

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
          <If when={roster().state === "error"}>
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
              alignItems: "flex-end",
              gap: SPACE_3,
            }}
          >
            <View style={{ flex: 1, minWidth: 260, maxWidth: 460 }}>
              <CompactField
                label="搜索角色"
                testID="roster-search-field"
                labelTestID="roster-search-label"
              >
                <TextInput
                  testID="roster-search"
                  accessibilityLabel="搜索角色名"
                  placeholder="搜索角色名"
                  value={query()}
                  onChange={({ value }) => query.set(value)}
                  style={{ width: "100%" }}
                />
              </CompactField>
            </View>
            <CompactField
              label="武器类型"
              testID="roster-weapon-field"
              labelTestID="roster-weapon-label"
            >
              <SelectControl
                label="武器类型筛选"
                testID="roster-filter-weapon"
                value={weaponFilter()}
                options={weaponOptions()}
                onChange={(value) => weaponFilter.set(value)}
                style={{ width: 150 }}
              />
            </CompactField>
            <CompactField
              label="排序"
              testID="roster-sort-field"
              labelTestID="roster-sort-label"
            >
              <SelectControl
                label="角色排序"
                testID="roster-sort"
                value={sort()}
                options={ROSTER_SORTS}
                onChange={(value) => sort.set(value)}
                style={{ width: 168 }}
              />
            </CompactField>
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
              {`显示 ${filtered().length} / ${roster().cards.length} 名角色`}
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
                  没有匹配的角色
                </Text>
                <Button
                  testID="roster-filter-clear"
                  label="清除筛选"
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
      ? `${weapon.name} · 精炼 ${weapon.refinement} · Lv.${weapon.level}`
      : `未装备 · ${card().weaponTypeLabel}`;
  };
  const artifactLine = () => card().artifactSet?.name ?? "未穿戴圣遗物";
  const artifactLabel = () => {
    const set = card().artifactSet;
    return set ? set.name : "圣遗物";
  };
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
          gap: SPACE_3,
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
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              alignItems: "flex-start",
              justifyContent: "space-between",
              gap: SPACE_2,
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
                width: 24,
                height: 24,
                flexShrink: 0,
                alignItems: "center",
                justifyContent: "center",
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().subtleCellBg,
              }}
            >
              <ElementGlyph
                elementKey={card().elementKey}
                size={16}
                color={p().ink}
              />
            </View>
          </View>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`${card().constellationLabel} · ${card().weaponTypeLabel}`}
          </Text>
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
              size={24}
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
              size={24}
              artifact
              accessibilityLabel={artifactLabel()}
            />
            <Text
              style={{
                flex: 1,
                minWidth: 0,
                fontSize: META,
                color: p().bodyInk,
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
            }}
          >
            {card().talentLine}
          </Text>
        </View>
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
    <Card
      testID={`detail-avatar-${card().identity}`}
      accessibilityLabel={card().name}
      selected={props.selected}
      onPress={props.onPress}
      style={{
        padding: SPACE_1,
        width: 56,
        alignItems: "center",
        gap: SPACE_1,
        borderColor: selected() ? p().accent : p().border,
        backgroundColor: selected() ? p().navActiveBg : p().card,
      }}
    >
      <ProfileAvatar
        icon={() => card().gachaIcon ?? card().icon}
        size={40}
        testID={`detail-avatar-image-${card().identity}`}
        accessibilityLabel={card().name}
      />
      <View style={{ height: 6, alignItems: "center", justifyContent: "center" }}>
        <If when={selected()}>
          <StatusDot tone="accent" size={6} testID={`detail-avatar-dot-${card().identity}`} />
        </If>
      </View>
    </Card>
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
  return (
    <View
      testID="profile-character-detail"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <View
        testID="profile-character-detail-topbar"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_3,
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
              paddingVertical: SPACE_1,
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
          }}
        >
          <Button
            testID="profile-character-detail-back"
            label={`全部角色 · ${rosterCards().length}`}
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
      </View>
      <View
        testID="profile-character-detail-layout"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_4,
        }}
      >
        <Card
          testID="profile-character-detail-summary"
          style={{
            width: 276,
            minWidth: 0,
            flexShrink: 0,
            gap: SPACE_3,
            alignItems: "stretch",
          }}
        >
          <ProfileIcon
            icon={() => detail().gachaIcon}
            testId="profile-character-detail-gacha"
            width={240}
            height={320}
            accessibilityLabel={iconLabel(detail().name, detail().gachaIcon)}
          />
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
            <View testID="profile-character-detail-name">
              <Text
                role="header"
                accessibilityLevel={2}
                style={{
                  fontSize: DETAIL_TITLE,
                  fontWeight: "600",
                  color: p().ink,
                }}
              >
                {detail().name}
              </Text>
            </View>
            <View
              style={{
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_2,
                flexWrap: "wrap",
              }}
            >
              <View
                style={{
                  width: 24,
                  height: 24,
                  alignItems: "center",
                  justifyContent: "center",
                  borderRadius: RADIUS_CONTROL,
                  borderWidth: 1,
                  borderColor: p().border,
                  backgroundColor: p().subtleCellBg,
                }}
                accessibilityLabel={`${detail().elementLabel}元素`}
              >
                <ElementGlyph elementKey={detail().elementKey} size={16} color={p().ink} />
              </View>
              <ProfileIcon
                icon={() => detail().icon}
                testId="profile-character-detail-icon"
                size={24}
                accessibilityLabel={detail().name}
              />
              <Text
                style={{
                  fontSize: BODY,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {detail().muted}
              </Text>
            </View>
          </View>
          <Hairline />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              gap: SPACE_2,
            }}
          >
            <DetailField
              testID="profile-character-detail-element"
              line={detail().elementLine}
            />
            <DetailField
              testID="profile-character-detail-level"
              line={detail().levelLine}
            />
            <DetailField
              testID="profile-character-detail-constellation"
              line={detail().constellationLine}
            />
            <DetailField
              testID="profile-character-detail-talents"
              line={detail().talentsLine}
            />
          </View>
          <If when={detail().libraryLink}>
            {(link) => (
              <Button
                testID={link().testId}
                label={link().label}
                variant="secondary"
                onPress={() =>
                  openEncyclopediaDetail(
                    { category: link().category, slug: link().slug },
                    { trailName: link().name },
                  )
                }
              />
            )}
          </If>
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
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              alignItems: "stretch",
              gap: SPACE_3,
            }}
          >
            <ProfileSectionCard
              testID={detail().weapon.testId}
              title="武器"
              gap={SPACE_3}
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
                <ProfileIcon
                  icon={weaponIcon}
                  testId={detail().weapon.iconTestId}
                  width={68}
                  height={68}
                  accessibilityLabel={iconLabel(detail().weapon.name, detail().weapon.icon)}
                />
                <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                  <Text
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "600",
                      color: p().ink,
                      numberOfLines: 1,
                      textOverflow: "ellipsis",
                    }}
                  >
                    {detail().weapon.name}
                  </Text>
                  <Text
                    testID="profile-character-detail-weapon-meta"
                    style={{
                      fontSize: BODY,
                      color: p().bodyInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {detail().weapon.equipped
                      ? `Lv.${detail().weapon.level} · 精炼 ${detail().weapon.refinement} 阶 · ${detail().weapon.weaponTypeLabel}`
                      : detail().weapon.weaponTypeLabel}
                  </Text>
                  <If when={detail().weapon.equipped}>
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        flexWrap: "wrap",
                        gap: SPACE_2,
                      }}
                    >
                      <PropertyRow
                        variant="compact"
                        label="基础攻击力"
                        value={detail().weapon.baseAttack ?? "—"}
                        valueTestID="profile-character-detail-weapon-attack"
                      />
                      <PropertyRow
                        variant="compact"
                        label={detail().weapon.secondaryLabel ?? "副属性"}
                        value={detail().weapon.secondaryValue ?? "—"}
                        valueTestID="profile-character-detail-weapon-secondary"
                      />
                    </View>
                  </If>
                </View>
              </View>
            </ProfileSectionCard>

            <ProfileSectionCard
              testID="profile-character-detail-talents-card"
              title="天赋"
              gap={SPACE_3}
              actions={
                <Button
                  testID="profile-character-detail-plan-talents"
                  label={detail().talents.planLabel}
                  variant="secondary"
                  onPress={() => props.onOpenGrowth(detail().growthKey)}
                />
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
                      style={{
                        width: "100%",
                        minWidth: 0,
                        gap: SPACE_1,
                        alignItems: "flex-start",
                      }}
                    >
                      <ProfileIcon
                        icon={() => talent().icon}
                        testId={`${talent().testId}-icon`}
                        size={44}
                        accessibilityLabel={`${talent().name} ${talent().label}`}
                      />
                      <Text
                        style={{
                          fontSize: META,
                          color: p().mutedInk,
                        }}
                      >
                        {talent().label}
                      </Text>
                      <Text
                        style={{
                          width: "100%",
                          minWidth: 0,
                          fontSize: BODY,
                          fontWeight: "500",
                          color: p().ink,
                          numberOfLines: 1,
                          textOverflow: "ellipsis",
                        }}
                      >
                        {talent().name}
                      </Text>
                      <Text
                        style={{
                          fontSize: META,
                          color: p().bodyInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {`Lv.${talent().level}`}
                      </Text>
                    </View>
                  )}
                </Each>
              </View>
              <If when={detail().talents.passives.length > 0}>
                <View
                  testID="profile-character-detail-passives"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <Each of={detail().talents.passives} key={(passive) => String(passive.index)}>
                    {(passive) => (
                      <View
                        testID={passive().testId}
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_1,
                          minWidth: 0,
                        }}
                      >
                        <ProfileIcon
                          icon={() => passive().icon}
                          testId={`${passive().testId}-icon`}
                          size={28}
                          accessibilityLabel={passive().name}
                        />
                        <Text
                          style={{
                            fontSize: META,
                            color: p().bodyInk,
                          }}
                        >
                          {passive().name}
                        </Text>
                      </View>
                    )}
                  </Each>
                </View>
              </If>
            </ProfileSectionCard>
          </View>

          <ProfileSectionCard
            testID="profile-character-detail-artifacts"
            title={`圣遗物 ${detail().artifacts.count}/5`}
            gap={SPACE_3}
            actions={
              <Button
                testID="profile-character-detail-manage-presets"
                label="管理预设与穿戴"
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
                  <Labeled testID="profile-character-detail-artifact-time">
                    {detail().artifacts.capturedText ?? ""}
                  </Labeled>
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
                <ProfileNestedCard
                  testID="profile-character-detail-artifact-list"
                  gap={SPACE_3}
                >
                  <View
                    testID="profile-character-detail-artifact-columns"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      display: "grid",
                      gridTemplateColumns: "repeat(5, minmax(0, 1fr))",
                      alignItems: "stretch",
                      gap: SPACE_3,
                    }}
                  >
                    <Each of={detail().artifacts.slots} key={(slot) => slot.slotKey}>
                      {(slot) => <ArtifactSlotColumn slot={slot} />}
                    </Each>
                  </View>
                </ProfileNestedCard>
                <View
                  testID="profile-character-detail-artifact-set-effects"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    display: "grid",
                    gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                    gap: SPACE_2,
                  }}
                >
                  <Each
                    of={detail().artifacts.setEffects}
                    key={(effect) => effect.setKey}
                  >
                    {(effect) => (
                      <View
                        testID={`profile-character-detail-set-effect-${effect().setKey}`}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          flexDirection: "row",
                          alignItems: "flex-start",
                          gap: SPACE_2,
                          padding: SPACE_2,
                          borderRadius: RADIUS_CONTROL,
                          borderWidth: 1,
                          borderColor: p().border,
                          backgroundColor: p().card,
                        }}
                      >
                        <ProfileIcon
                          icon={() => effect().icon}
                          testId={`profile-character-detail-set-icon-${effect().setKey}`}
                          size={32}
                          artifact
                          accessibilityLabel={effect().setName}
                        />
                        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                          <Text
                            style={{
                              fontSize: BODY,
                              fontWeight: "500",
                              color: p().ink,
                            }}
                          >
                            {`${effect().setName} · ${effect().count} 件`}
                          </Text>
                          <Each of={effect().effects} key={(row) => String(row.pieces)}>
                            {(row) => (
                              <Text
                                style={{
                                  width: "100%",
                                  minWidth: 0,
                                  fontSize: META,
                                  color: p().bodyInk,
                                }}
                              >
                                {`${row().pieces} 件套：${row().text}`}
                              </Text>
                            )}
                          </Each>
                        </View>
                      </View>
                    )}
                  </Each>
                  <If when={detail().artifacts.setEffects.length === 0}>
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
              gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
              alignItems: "stretch",
              gap: SPACE_3,
            }}
          >
            <ProfileSectionCard
              testID="profile-character-detail-stats-card"
              title="角色面板"
              gap={SPACE_2}
            >
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                  gap: SPACE_2,
                }}
              >
                <Each of={detail().stats.rows} key={(row) => row.testId}>
                  {(row) => (
                    <PropertyRow
                      variant="compact"
                      label={row().label}
                      value={row().value}
                      valueTestID={row().testId}
                    />
                  )}
                </Each>
              </View>
              <Text
                testID="profile-character-detail-stats-disclaimer"
                style={{
                  width: "100%",
                  minWidth: 0,
                  fontSize: META,
                  color: p().mutedInk,
                }}
              >
                {detail().stats.disclaimer}
              </Text>
            </ProfileSectionCard>

            <ProfileSectionCard
              testID="profile-character-detail-constellations-card"
              title="命之座"
              gap={SPACE_2}
            >
              <View
                testID="profile-character-detail-constellation-grid"
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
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
                        alignItems: "center",
                        gap: SPACE_1,
                        padding: SPACE_2,
                        borderRadius: RADIUS_CONTROL,
                        borderWidth: 1,
                        borderColor: row().unlocked ? p().accent : p().border,
                        backgroundColor: row().unlocked
                          ? p().navActiveBg
                          : p().subtleCellBg,
                      }}
                    >
                      <ProfileIcon
                        icon={() => row().icon}
                        testId={`profile-character-detail-constellation-icon-${row().level}`}
                        size={36}
                        accessibilityLabel={row().name}
                      />
                      <View
                        style={{
                          flexDirection: "row",
                          alignItems: "center",
                          gap: SPACE_1,
                          minWidth: 0,
                        }}
                      >
                        <StatusDot
                          tone={row().unlocked ? "accent" : "neutral"}
                          size={6}
                        />
                        <Text
                          style={{
                            fontSize: EYEBROW,
                            fontWeight: "600",
                            color: row().unlocked ? p().navActiveInk : p().mutedInk,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {`C${row().level} · ${row().unlocked ? "已解锁" : "未解锁"}`}
                        </Text>
                      </View>
                      <Text
                        style={{
                          width: "100%",
                          minWidth: 0,
                          fontSize: META,
                          color: row().unlocked ? p().ink : p().mutedInk,
                          numberOfLines: 1,
                          textOverflow: "ellipsis",
                          textAlign: "center",
                        }}
                      >
                        {row().name}
                      </Text>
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
                {`+${slot().level ?? 0}`}
              </Text>
            </View>
          </If>
        </View>
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {slot().slotLabel}
          </Text>
          <Text
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              fontWeight: "500",
              color: p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {slot().hasArtifact ? slot().setName : "空位"}
          </Text>
        </View>
      </View>
      <Hairline />
      <View
        testID={`${slot().testId}-main-stat`}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <Text style={{ fontSize: META, color: p().mutedInk }}>
          {slot().mainStatLabel ?? "主词条"}
        </Text>
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "500",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {slot().mainStatValue || "—"}
        </Text>
      </View>
      <Hairline />
      <View
        testID={`${slot().testId}-substats`}
        style={{ width: "100%", minWidth: 0, gap: SPACE_1, alignItems: "stretch" }}
      >
        <Each of={slot().substats ?? []} key={(stat) => stat.key}>
          {(stat) => (
            <View style={{ width: "100%", minWidth: 0, alignItems: "flex-end" }}>
              <Text
                style={{
                  fontSize: META,
                  color: p().bodyInk,
                  fontVariant: ["tabular-nums"],
                  textAlign: "right",
                }}
              >
                {`${stat().label} +${stat().value}`}
              </Text>
            </View>
          )}
        </Each>
        <If when={(slot().substats?.length ?? 0) === 0}>
          <Text style={{ fontSize: META, color: p().mutedInk, textAlign: "right" }}>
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
