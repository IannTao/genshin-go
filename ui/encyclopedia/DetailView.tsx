//! Game library detail inspection: hero area, character sub-tabs with the
//! Traveler element switch, live calculations, icon chips and nested back stack.

import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  EmptyState,
  FilterChip,
  Icon,
  IconButton,
  Pagination,
  PageTabs,
  PillBadge,
  PropertyRow,
  RarityBadge,
  SegmentedControl,
  SelectControl,
  focusRing,
} from "../design/components";
import {
  ICON_CHEVRON_RIGHT,
  ICON_ELEMENT_ANEMO,
  ICON_ELEMENT_CRYO,
  ICON_ELEMENT_DENDRO,
  ICON_ELEMENT_ELECTRO,
  ICON_ELEMENT_GEO,
  ICON_ELEMENT_HYDRO,
  ICON_ELEMENT_PYRO,
  ICON_GEM,
} from "../design/icons";
import {
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
} from "../design/spacing";
import { MOTION_HOVER_MS } from "../design/motion";
import { p } from "../design/tokens";
import { BODY, CONTROL, DETAIL_TITLE, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { PAGES } from "../shell/navigation";
import {
  AbilityIcon,
  ChipRow,
  EntryImage,
  NestedCard,
  OwnedBadge,
  SectionCard,
  SplitColumns,
  motionMs,
} from "./parts";
import type {
  EncyclopediaAscensionGroup as AscensionGroup,
  EncyclopediaDetailResponse as DetailResponse,
  EncyclopediaLinkRef as LinkRef,
  EncyclopediaPagedLinks as PagedLinks,
} from "genshin-go/native";
import type {
  CharacterTab,
  DetailState,
  EncyclopediaRouteEntry,
  WeaponAppearance,
} from "./types";
import { categoryLabelFor } from "./types";

const LEVELS: readonly number[] = Array.from({ length: 90 }, (_, index) => index + 1);
const TALENT_LEVELS: readonly number[] = [
  1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const REFINEMENT_RANKS: readonly number[] = [1, 2, 3, 4, 5];
const QUICK_LEVELS = [
  { id: "1", label: "1", level: 1, phase: 0 },
  { id: "40", label: "40", level: 40, phase: 1 },
  { id: "60", label: "60", level: 60, phase: 3 },
  { id: "70", label: "70", level: 70, phase: 4 },
  { id: "80", label: "80", level: 80, phase: 5 },
  { id: "80-ascended", label: "80突", level: 80, phase: 6 },
  { id: "90", label: "90", level: 90, phase: 6 },
] as const;

const ELEMENT_ICONS: Record<string, string> = {
  Anemo: ICON_ELEMENT_ANEMO,
  Geo: ICON_ELEMENT_GEO,
  Electro: ICON_ELEMENT_ELECTRO,
  Hydro: ICON_ELEMENT_HYDRO,
  Pyro: ICON_ELEMENT_PYRO,
  Cryo: ICON_ELEMENT_CRYO,
  Dendro: ICON_ELEMENT_DENDRO,
};

const CHARACTER_TABS: readonly { value: CharacterTab; label: string }[] = [
  { value: "stats", label: "属性试算" },
  { value: "talents", label: "天赋与倍率" },
  { value: "constellations", label: "命座" },
  { value: "materials", label: "突破与天赋材料" },
];

function phaseBounds(caps: number[], phase: number): [number, number] {
  const index = Math.min(Math.max(phase, 0), Math.max(caps.length - 1, 0));
  const maximum = caps[index] ?? 90;
  const minimum = index > 0 ? (caps[index - 1] ?? 1) : 1;
  return [minimum, maximum];
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.min(Math.max(value, minimum), maximum);
}

export interface DetailViewProps {
  detail: () => DetailResponse;
  stack: () => EncyclopediaRouteEntry[];
  origin: () => PageKey | null;
  state: () => DetailState;
  columns: number;
  expanded: boolean;
  uid: () => string | null;
  onBack: () => void;
  onBackTo: (index: number) => void;
  onStayInLibrary: () => void;
  onOpenLink: (link: LinkRef) => void;
  onUpdateState: (patch: Partial<DetailState>) => void;
  onToggleExpand: () => void;
  onOpenPanel: (tab: "roster" | "growth") => void;
}

function BackBar(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const label = () => {
    const stack = ctx.stack();
    if (stack.length > 1) return "返回上一级";
    const origin = ctx.origin();
    if (origin) return `返回${PAGES[origin].label}`;
    return "返回资料库";
  };
  const segments = () => {
    const stack = ctx.stack();
    const origin = ctx.origin();
    const detail = ctx.detail();
    const result: Array<{ label: string; target: number | null }> = [];
    if (origin) {
      result.push({ label: PAGES[origin].label, target: -1 });
    } else {
      result.push({ label: "游戏资料库", target: -1 });
    }
    stack.forEach((entry, index) => {
      const name =
        entry.trailName ??
        (index === stack.length - 1 ? detail.plainName : "") ??
        "";
      const active = index === stack.length - 1;
      result.push({
        label: `${categoryLabelFor(entry.target.category)} ${name}`.trim(),
        target: active ? null : index,
      });
    });
    return result;
  };
  return (
    <View
      testID="encyclopedia-detail-bar"
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <If when={ctx.origin()}>
        {(origin) => (
          <View
            testID="encyclopedia-source-icon"
            style={{
              width: 24,
              height: 24,
              borderRadius: RADIUS_INNER,
              backgroundColor: p().subtleCellBg,
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
            }}
          >
            <Icon markup={PAGES[origin()].icon} color={p().mutedInk} size={16} />
          </View>
        )}
      </If>
      <Button
        label={label()}
        variant="secondary"
        testID="encyclopedia-detail-back"
        onPress={ctx.onBack}
      />
      <View
        testID="encyclopedia-detail-trail"
        style={{
          flex: 1,
          minWidth: 120,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <Each of={segments()} key={(segment) => segment.label + String(segment.target)}>
          {(segment, index) => {
            const target = () => segment().target;
            const labelText = () => segment().label;
            return (
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                  minWidth: 0,
                }}
              >
                <If when={index() > 0}>
                  <Icon markup={ICON_CHEVRON_RIGHT} color={p().mutedInk} size={16} />
                </If>
                <If
                  when={target() != null}
                  else={
                    <Text
                      style={{
                        fontSize: META,
                        fontWeight: "500",
                        color: p().ink,
                        minWidth: 0,
                      }}
                    >
                      {labelText()}
                    </Text>
                  }
                >
                  <BaseButton
                    testID={
                      target() === -1
                        ? "encyclopedia-detail-crumb-origin"
                        : `encyclopedia-detail-crumb-${target() ?? 0}`
                    }
                    accessibilityLabel={labelText()}
                    onPress={() => ctx.onBackTo(target() ?? -1)}
                    style={{
                      paddingHorizontal: SPACE_1,
                      paddingVertical: MICRO,
                      borderRadius: RADIUS_INNER,
                      backgroundColor: "transparent",
                    }}
                    hoverStyle={{ backgroundColor: p().navHoverBg }}
                    activeStyle={{ backgroundColor: p().buttonPressBg }}
                    focusVisibleStyle={focusRing()}
                  >
                    <Text
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        minWidth: 0,
                        numberOfLines: 1,
                      }}
                    >
                      {labelText()}
                    </Text>
                  </BaseButton>
                </If>
              </View>
            );
          }}
        </Each>
      </View>
      <If when={ctx.origin()}>
        <Button
          label="留在本页浏览完整资料库"
          variant="outline"
          testID="encyclopedia-detail-stay"
          onPress={ctx.onStayInLibrary}
        />
      </If>
      <Button
        label={ctx.expanded ? "恢复双栏" : "展开全宽"}
        variant="outline"
        testID="encyclopedia-detail-expand"
        expanded={ctx.expanded}
        onPress={ctx.onToggleExpand}
      />
    </View>
  );
}

function OwnershipBadges(props: { ctx: DetailViewProps }) {
  const detail = () => props.ctx.detail();
  const ownership = () => detail().ownership;
  return (
    <>
      <If when={ownership()?.ownedLabel}>
        {(label) => (
          <OwnedBadge testID="encyclopedia-detail-owned" label={label()} />
        )}
      </If>
      <If
        when={
          detail().category === "achievement-groups" &&
          (ownership()?.completedCount ?? 0) > 0 &&
          !ownership()?.completed
        }
      >
        <PillBadge
          testID="encyclopedia-detail-owned"
          tone="neutral"
          label={`已完成 ${ownership()?.completedCount ?? 0}/${ownership()?.memberCount ?? 0}`}
        />
      </If>
    </>
  );
}

function ArchiveCard(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const detail = () => ctx.detail();
  const archive = () => detail().archive;
  const isCharacter = () => detail().category === "characters";
  const isWeapon = () => detail().category === "weapons";
  const weaponAppearance = () => ctx.state().weaponAppearance ?? "initial";
  const heroKind = () => (isWeapon() && weaponAppearance() === "ascension" ? "ascension" : "entry");
  return (
    <SectionCard testID="encyclopedia-detail-archive" title="档案">
      <View
        testID="encyclopedia-detail-hero"
        style={{
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_3,
          minWidth: 0,
        }}
      >
        <If when={archive()}>
          {(item) => (
            <Each
              of={[
                isCharacter() ? "side" : isWeapon() ? heroKind() : "entry",
              ]}
              key={(kind) => kind}
            >
              {(kind) => (
                <EntryImage
                  category={item().category}
                  slug={item().slug}
                  kind={kind() as "entry" | "side" | "ascension"}
                  size={kind() === "side" ? 96 : 72}
                  width={kind() === "side" ? 96 : 72}
                  height={kind() === "side" ? 112 : 72}
                  rarity={item().rarity}
                  testID={
                    kind() === "side"
                      ? "encyclopedia-hero-side"
                      : kind() === "ascension"
                        ? "encyclopedia-hero-weapon-ascension"
                        : kind() === "entry" && isWeapon()
                          ? "encyclopedia-hero-weapon-initial"
                          : undefined
                  }
                  accessibilityLabel={`${item().name}${item().rarity != null ? ` · ${item().rarity} 星` : ""}`}
                />
              )}
            </Each>
          )}
        </If>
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
              testID="encyclopedia-detail-name"
              style={{
                fontSize: DETAIL_TITLE,
                fontWeight: "600",
                color: p().ink,
                minWidth: 0,
              }}
            >
              {archive()?.name ?? detail().plainName}
            </Text>
            <If when={archive()?.rarity != null}>
              <RarityBadge rarity={archive()?.rarity ?? 0} />
            </If>
            <OwnershipBadges ctx={ctx} />
          </View>
          <If when={(archive()?.facts ?? "").length > 0}>
            <Text
              testID="encyclopedia-detail-facts"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {archive()?.facts ?? ""}
            </Text>
          </If>
          <If when={(archive()?.blurb ?? "").length > 0}>
            <Text
              testID="encyclopedia-detail-blurb"
              style={{ fontSize: BODY, color: p().bodyInk }}
            >
              {archive()?.blurb ?? ""}
            </Text>
          </If>
          <If when={isWeapon()}>
            <SegmentedControl
              label="武器外观"
              testID="encyclopedia-weapon-appearance"
              value={weaponAppearance()}
              options={[
                {
                  value: "initial",
                  label: "初始外观",
                  testID: "encyclopedia-weapon-appearance-initial",
                },
                {
                  value: "ascension",
                  label: "突破外观",
                  testID: "encyclopedia-weapon-appearance-ascension",
                },
              ]}
              onChange={(value) =>
                ctx.onUpdateState({ weaponAppearance: value as WeaponAppearance })
              }
            />
          </If>
          <If when={ctx.uid() != null && (isCharacter() || isWeapon())}>
            <View
              testID="encyclopedia-detail-actions"
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <Button
                label="查看我的面板"
                variant="secondary"
                testID="encyclopedia-action-panel"
                onPress={() => ctx.onOpenPanel("roster")}
              />
              <Button
                label="加入养成计划"
                variant="outline"
                testID="encyclopedia-action-growth"
                onPress={() => ctx.onOpenPanel("growth")}
              />
            </View>
          </If>
        </View>
      </View>
    </SectionCard>
  );
}

function LevelSelector(props: { ctx: DetailViewProps; caps: number[] }) {
  const ctx = props.ctx;
  const selectLevel = (level: number) => {
    const first = props.caps.findIndex((cap) => cap >= level);
    const phase = first < 0 ? Math.max(props.caps.length - 1, 0) : first;
    ctx.onUpdateState({ level, phase });
  };
  const selectPhase = (phase: number) => {
    const [minimum, maximum] = phaseBounds(props.caps, phase);
    ctx.onUpdateState({
      phase,
      level: clamp(ctx.state().level, minimum, maximum),
    });
  };
  const stepLevel = (delta: number) => {
    const state = ctx.state();
    const [minimum, maximum] = phaseBounds(props.caps, state.phase);
    ctx.onUpdateState({ level: clamp(state.level + delta, minimum, maximum) });
  };
  return (
    <View testID="encyclopedia-level-controls" style={{ gap: SPACE_2 }}>
      <Text
        testID="encyclopedia-stats-status"
        style={{
          fontSize: CONTROL,
          fontWeight: "500",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`等级 ${ctx.state().level} · 突破 ${ctx.state().phase} 阶`}
      </Text>
      <View
        testID="encyclopedia-level-quick"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Each of={QUICK_LEVELS} key={(item) => item.id}>
          {(item) => (
            <FilterChip
              label={item().label}
              testID={`encyclopedia-level-quick-${item().id}`}
              selected={
                ctx.state().level === item().level && ctx.state().phase === item().phase
              }
              onPress={() =>
                ctx.onUpdateState({ level: item().level, phase: item().phase })
              }
            />
          )}
        </Each>
      </View>
      <View
        testID="encyclopedia-level-options"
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
          label="−1"
          variant="secondary"
          testID="encyclopedia-level-prev"
          disabled={ctx.state().level <= phaseBounds(props.caps, ctx.state().phase)[0]}
          onPress={() => stepLevel(-1)}
        />
        <SelectControl
          label="等级"
          testID="encyclopedia-level-select"
          menuTestID="encyclopedia-level-menu"
          value={String(ctx.state().level)}
          options={LEVELS.map((level) => ({
            value: String(level),
            label: `${level} 级`,
            testID: `encyclopedia-level-${level}`,
          }))}
          onChange={(value) => selectLevel(Number(value))}
        />
        <Button
          label="+1"
          variant="secondary"
          testID="encyclopedia-level-next"
          disabled={ctx.state().level >= phaseBounds(props.caps, ctx.state().phase)[1]}
          onPress={() => stepLevel(1)}
        />
      </View>
      <View testID="encyclopedia-phase-options" style={{ width: "100%", minWidth: 0 }}>
        <SegmentedControl
          label="突破阶段"
          testID="encyclopedia-phase"
          value={String(ctx.state().phase)}
          options={props.caps.map((_, index) => ({
            value: String(index),
            label: `${index} 阶`,
            testID: `encyclopedia-phase-${index}`,
          }))}
          onChange={(value) => selectPhase(Number(value))}
        />
      </View>
    </View>
  );
}

function ErrorNote(props: { message: string }) {
  return <AlertBanner tone="danger" message={props.message || "资料暂不可用"} />;
}

function CostSection(props: {
  testID: string;
  title: string;
  groups: AscensionGroup[] | null;
  onLink: (link: LinkRef) => void;
}) {
  const hasGroups = () => (props.groups ?? []).length > 0;
  return (
    <If when={hasGroups()}>
      <SectionCard testID={props.testID} title={props.title}>
        <Each of={props.groups ?? []} key={(group) => String(group.phase)}>
          {(group) => (
            <View style={{ gap: SPACE_1 }}>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {group().label}
              </Text>
              <ChipRow chips={group().chips} onLink={props.onLink} />
            </View>
          )}
        </Each>
      </SectionCard>
    </If>
  );
}

function TalentCostSection(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  const hasCosts = () =>
    (character()?.talentCosts.length ?? 0) > 0 ||
    (character()?.talentCostSummary.length ?? 0) > 0;
  return (
    <If when={hasCosts()}>
      <SectionCard
        testID="encyclopedia-detail-talent-materials"
        title="天赋材料"
        actions={
          <SegmentedControl
            label="天赋材料视图"
            testID="encyclopedia-talent-cost-view"
            value={ctx.state().talentCostView ?? "summary"}
            options={[
              {
                value: "summary",
                label: "累计汇总",
                testID: "encyclopedia-talent-cost-view-summary",
              },
              {
                value: "staged",
                label: "分阶查看",
                testID: "encyclopedia-talent-cost-view-staged",
              },
            ]}
            onChange={(value) =>
              ctx.onUpdateState({ talentCostView: value as DetailState["talentCostView"] })
            }
          />
        }
      >
        <If
          when={ctx.state().talentCostView === "staged"}
          else={
            <ChipRow
              chips={character()?.talentCostSummary ?? []}
              onLink={ctx.onOpenLink}
            />
          }
        >
          <Each of={character()?.talentCosts ?? []} key={(group) => String(group.phase)}>
            {(group) => (
              <View style={{ gap: SPACE_1 }}>
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {group().label}
                </Text>
                <ChipRow chips={group().chips} onLink={ctx.onOpenLink} />
              </View>
            )}
          </Each>
        </If>
      </SectionCard>
    </If>
  );
}

function CharacterStatsCard(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  return (
    <If when={character()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-stats" title="属性试算">
          <LevelSelector ctx={ctx} caps={data().levelCaps} />
          <If
            when={data().stats.ok}
            else={<ErrorNote message={data().stats.error ?? "无法试算"} />}
          >
            <View style={{ gap: SPACE_1 }}>
              <PropertyRow
                variant="compact"
                emphasis
                label="生命值"
                value={data().stats.hp ?? "—"}
                valueTestID="encyclopedia-stat-hp"
              />
              <PropertyRow
                variant="compact"
                emphasis
                label="攻击力"
                value={data().stats.attack ?? "—"}
                valueTestID="encyclopedia-stat-attack"
              />
              <PropertyRow
                variant="compact"
                emphasis
                label="防御力"
                value={data().stats.defense ?? "—"}
                valueTestID="encyclopedia-stat-defense"
              />
              <PropertyRow
                variant="compact"
                emphasis
                label="暴击率"
                value={data().stats.critRate ?? "—"}
                valueTestID="encyclopedia-stat-crit-rate"
              />
              <PropertyRow
                variant="compact"
                emphasis
                label="暴击伤害"
                value={data().stats.critDamage ?? "—"}
                valueTestID="encyclopedia-stat-crit-damage"
              />
              <PropertyRow
                variant="compact"
                emphasis
                label="突破加成"
                value={data().stats.specialized ?? "—"}
                valueTestID="encyclopedia-stat-specialized"
              />
            </View>
          </If>
        </SectionCard>
      )}
    </If>
  );
}

function CharacterTalentsCard(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  const detail = () => ctx.detail();
  return (
    <If when={character()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-talents" title="天赋与倍率">
          <View
            testID="encyclopedia-talent-levels"
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Text style={{ fontSize: META, color: p().mutedInk }}>天赋等级</Text>
            <Button
              label="−1"
              variant="secondary"
              testID="encyclopedia-talent-level-prev"
              disabled={data().talents.level <= TALENT_LEVELS[0]}
              onPress={() =>
                ctx.onUpdateState({
                  talentLevel: Math.max(TALENT_LEVELS[0], data().talents.level - 1),
                })
              }
            />
            <Text
              testID="encyclopedia-talent-level-value"
              style={{
                fontSize: CONTROL,
                fontWeight: "500",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`${data().talents.level} 级`}
            </Text>
            <Button
              label="+1"
              variant="secondary"
              testID="encyclopedia-talent-level-next"
              disabled={
                data().talents.level >= TALENT_LEVELS[TALENT_LEVELS.length - 1]
              }
              onPress={() =>
                ctx.onUpdateState({
                  talentLevel: Math.min(
                    TALENT_LEVELS[TALENT_LEVELS.length - 1],
                    data().talents.level + 1,
                  ),
                })
              }
            />
          </View>
          <Each of={data().talents.groups} key={(group) => group.name}>
            {(group, index) => (
              <NestedCard testID={`encyclopedia-talent-${index()}`}>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <If when={group().iconName.length > 0}>
                    <AbilityIcon
                      category="characters"
                      slug={detail().slug}
                      iconName={group().iconName}
                      element={detail().character?.selectedElement ?? undefined}
                      testID={`encyclopedia-talent-icon-${index()}`}
                      size={36}
                      rarity={detail().archive?.rarity ?? null}
                      accessibilityLabel={group().name}
                    />
                  </If>
                  <Text
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "600",
                      color: p().ink,
                      flex: 1,
                      minWidth: 0,
                    }}
                  >
                    {group().name}
                  </Text>
                </View>
                <If when={group().description.length > 0}>
                  <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                    {group().description}
                  </Text>
                </If>
                <Each of={group().rows} key="index">
                  {(row) => (
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        justifyContent: "space-between",
                        gap: SPACE_2,
                      }}
                    >
                      <Text style={{ fontSize: BODY, color: p().bodyInk, minWidth: 0 }}>
                        {row().label}
                      </Text>
                      <Text
                        style={{
                          fontSize: BODY,
                          color: p().bodyInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {row().value}
                      </Text>
                    </View>
                  )}
                </Each>
                <If when={group().error != null}>
                  <Text style={{ fontSize: META, color: p().dangerInk }}>
                    {group().error ?? ""}
                  </Text>
                </If>
              </NestedCard>
            )}
          </Each>
          <Each of={data().talents.passives} key={(passive) => passive.name}>
            {(passive, index) => (
              <NestedCard testID={`encyclopedia-passive-${index()}`}>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    alignItems: "center",
                    gap: SPACE_2,
                  }}
                >
                  <If when={passive().iconName.length > 0}>
                    <AbilityIcon
                      category="characters"
                      slug={detail().slug}
                      iconName={passive().iconName}
                      element={detail().character?.selectedElement ?? undefined}
                      testID={`encyclopedia-passive-icon-${index()}`}
                      size={32}
                      rarity={detail().archive?.rarity ?? null}
                      accessibilityLabel={passive().name}
                    />
                  </If>
                  <Text
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "600",
                      color: p().ink,
                      flex: 1,
                      minWidth: 0,
                    }}
                  >
                    {`固有天赋 · ${passive().name}`}
                  </Text>
                </View>
                <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                  {passive().description}
                </Text>
              </NestedCard>
            )}
          </Each>
        </SectionCard>
      )}
    </If>
  );
}

function CharacterConstellationsCard(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  const detail = () => ctx.detail();
  return (
    <If when={character()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-constellations" title="命座">
          <If
            when={data().constellations.length > 0}
            else={
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                该角色未收录命座资料
              </Text>
            }
          >
            <View
              style={{
                width: "100%",
                minWidth: 0,
                display: "grid",
                gridTemplateColumns: `repeat(${ctx.columns >= 2 ? 2 : 1}, minmax(0, 1fr))`,
                gap: SPACE_2,
              }}
            >
              <Each of={data().constellations} key={(item) => String(item.level)}>
                {(item) => (
                  <NestedCard testID={`encyclopedia-constellation-${item().level}`}>
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_2,
                      }}
                    >
                      <If when={item().iconName.length > 0}>
                        <AbilityIcon
                          category="characters"
                          slug={detail().slug}
                          iconName={item().iconName}
                          element={detail().character?.selectedElement ?? undefined}
                          testID={`encyclopedia-constellation-icon-${item().level}`}
                          size={32}
                          rarity={detail().archive?.rarity ?? null}
                          accessibilityLabel={item().title}
                        />
                      </If>
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "600",
                          color: p().ink,
                          fontVariant: ["tabular-nums"],
                          flex: 1,
                          minWidth: 0,
                        }}
                      >
                        {item().title}
                      </Text>
                    </View>
                    <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                      {item().description}
                    </Text>
                  </NestedCard>
                )}
              </Each>
            </View>
          </If>
        </SectionCard>
      )}
    </If>
  );
}

function CharacterMaterialsTab(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  return (
    <View testID="encyclopedia-detail-materials-tab" style={{ gap: SPACE_3, minWidth: 0 }}>
      <CostSection
        testID="encyclopedia-detail-ascension-materials"
        title="突破材料"
        groups={character()?.ascension ?? null}
        onLink={ctx.onOpenLink}
      />
      <TalentCostSection ctx={ctx} />
    </View>
  );
}

function TravelerStrip(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const elements = () => ctx.detail().character?.elements ?? [];
  return (
    <If when={elements().length > 0}>
      <View
        testID="encyclopedia-traveler-elements"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Each of={elements()} key={(item) => item.key}>
          {(item) => (
            <IconButton
              icon={ELEMENT_ICONS[item().key] ?? ICON_GEM}
              label={`${item().label}元素`}
              tooltip={`${item().label}元素`}
              testID={`encyclopedia-traveler-element-${item().key.toLowerCase()}`}
              selected={item().selected}
              size={32}
              onPress={() => ctx.onUpdateState({ element: item().key })}
            />
          )}
        </Each>
      </View>
    </If>
  );
}

function CharacterDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  const tab = () => ctx.state().characterTab ?? "stats";
  return (
    <If when={character()}>
      <View style={{ gap: SPACE_3, minWidth: 0 }}>
        <TravelerStrip ctx={ctx} />
        <PageTabs
          label="角色详情页签"
          testIDPrefix="encyclopedia-character-tab"
          value={tab()}
          options={CHARACTER_TABS}
          onChange={(value) =>
            ctx.onUpdateState({ characterTab: value as CharacterTab })
          }
        />
        <If when={tab() === "stats"}>
          <CharacterStatsCard ctx={ctx} />
        </If>
        <If when={tab() === "talents"}>
          <CharacterTalentsCard ctx={ctx} />
        </If>
        <If when={tab() === "constellations"}>
          <CharacterConstellationsCard ctx={ctx} />
        </If>
        <If when={tab() === "materials"}>
          <CharacterMaterialsTab ctx={ctx} />
        </If>
      </View>
    </If>
  );
}

function WeaponDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const weapon = () => ctx.detail().weapon;
  return (
    <If when={weapon()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <SectionCard testID="encyclopedia-detail-stats" title="属性试算">
            <LevelSelector ctx={ctx} caps={data().levelCaps} />
            <If
              when={data().stats.ok}
              else={<ErrorNote message={data().stats.error ?? "无法试算"} />}
            >
              <View style={{ gap: SPACE_1 }}>
                <PropertyRow
                  variant="compact"
                  emphasis
                  label="基础攻击力"
                  value={data().stats.attack ?? "—"}
                  valueTestID="encyclopedia-weapon-attack"
                />
                <PropertyRow
                  variant="compact"
                  emphasis
                  label="副属性"
                  value={data().stats.secondary ?? "—"}
                  valueTestID="encyclopedia-weapon-specialized"
                />
              </View>
            </If>
          </SectionCard>
          <SplitColumns
            columns={ctx.columns}
            left={
              <SectionCard testID="encyclopedia-detail-refinement" title="精炼效果">
                <View
                  testID="encyclopedia-refinement-levels"
                  style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
                >
                  <Text style={{ fontSize: META, color: p().mutedInk }}>精炼阶数</Text>
                  <SegmentedControl
                    label="精炼阶数"
                    testID="encyclopedia-refinement"
                    value={String(ctx.state().rank)}
                    options={REFINEMENT_RANKS.map((rank) => ({
                      value: String(rank),
                      label: `${rank} 阶`,
                      testID: `encyclopedia-refinement-${rank}`,
                    }))}
                    onChange={(value) => ctx.onUpdateState({ rank: Number(value) })}
                  />
                </View>
                <If
                  when={data().refinement.ok}
                  else={
                    <ErrorNote message={data().refinement.error ?? "无法读取精炼效果"} />
                  }
                >
                  <Text
                    testID="encyclopedia-refinement-description"
                    style={{ fontSize: BODY, color: p().ink }}
                  >
                    {data().refinement.description ?? ""}
                  </Text>
                  <If when={(data().refinement.values?.length ?? 0) > 0}>
                    <Text
                      testID="encyclopedia-refinement-values"
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {`数值：${(data().refinement.values ?? []).join(" · ")}`}
                    </Text>
                  </If>
                </If>
              </SectionCard>
            }
            right={
              <CostSection
                testID="encyclopedia-detail-materials"
                title="突破材料"
                groups={data().ascension ?? null}
                onLink={ctx.onOpenLink}
              />
            }
          />
        </View>
      )}
    </If>
  );
}

function PagerRow(props: {
  scope: string;
  page: number;
  pageCount: number;
  status: string;
  onChange: (page: number) => void;
}) {
  return (
    <Pagination
      testID={`${props.scope}-pager`}
      page={props.page}
      pageCount={props.pageCount}
      status={props.status}
      statusTestID={`${props.scope}-status`}
      prevTestID={`${props.scope}-prev`}
      nextTestID={`${props.scope}-next`}
      onChange={props.onChange}
    />
  );
}

function PagedLinksRow(props: {
  scope: string;
  paged: PagedLinks;
  onOpenLink: (link: LinkRef) => void;
  onPage: (page: number) => void;
}) {
  const status = () =>
    `共 ${props.paged.total} 项 · 第 ${props.paged.page + 1} / ${Math.max(1, props.paged.pageCount)} 页`;
  return (
    <View style={{ gap: SPACE_2, minWidth: 0 }}>
      <ChipRow
        chips={props.paged.entries.map((link) => ({
          label: link.name,
          testId: link.testId,
          target: link,
        }))}
        onLink={props.onOpenLink}
      />
      <If when={props.paged.pageCount > 1}>
        <PagerRow
          scope={props.scope}
          page={props.paged.page}
          pageCount={props.paged.pageCount}
          status={status()}
          onChange={props.onPage}
        />
      </If>
    </View>
  );
}

function MaterialDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const material = () => ctx.detail().material;
  return (
    <If when={material()}>
      {(data) => (
        <SplitColumns
          columns={ctx.columns}
          left={
            <>
              <If when={data().sources.length > 0}>
                <SectionCard testID="encyclopedia-detail-sources" title="获取来源">
                  <Each of={data().sources} key="index">
                    {(source) => (
                      <Text style={{ fontSize: META, color: p().mutedInk }}>
                        {`· ${source()}`}
                      </Text>
                    )}
                  </Each>
                </SectionCard>
              </If>
              <If when={data().domain.has}>
                <SectionCard testID="encyclopedia-detail-domain" title="对应秘境">
                  <If
                    when={data().domain.link}
                    else={
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "600",
                          color: p().ink,
                        }}
                      >
                        {data().domain.name ?? ""}
                      </Text>
                    }
                  >
                    {(link) => (
                      <ChipRow
                        chips={[
                          {
                            label: link().name,
                            testId: link().testId,
                            target: link(),
                          },
                        ]}
                        onLink={ctx.onOpenLink}
                      />
                    )}
                  </If>
                  <If when={data().domain.days}>
                    <Text
                      testID="encyclopedia-material-days"
                      style={{
                        fontSize: BODY,
                        color: p().bodyInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {data().domain.days ?? ""}
                    </Text>
                  </If>
                </SectionCard>
              </If>
            </>
          }
          right={
            <>
              <If when={data().recipe.has}>
                <SectionCard testID="encyclopedia-detail-recipe" title="合成配方">
                  <If when={data().recipe.moraChip}>
                    {(chip) => (
                      <ChipRow chips={[chip()]} onLink={ctx.onOpenLink} />
                    )}
                  </If>
                  <ChipRow
                    chips={data().recipe.chips ?? []}
                    onLink={ctx.onOpenLink}
                  />
                </SectionCard>
              </If>
              <If when={!data().users.empty}>
                <SectionCard testID="encyclopedia-detail-users" title="适用角色与武器">
                  <If when={data().users.characters.total > 0}>
                    <View style={{ gap: SPACE_1 }}>
                      <Text style={{ fontSize: META, color: p().mutedInk }}>角色</Text>
                      <PagedLinksRow
                        scope="encyclopedia-detail-users-characters"
                        paged={data().users.characters}
                        onOpenLink={ctx.onOpenLink}
                        onPage={(page) => ctx.onUpdateState({ characterPage: page })}
                      />
                    </View>
                  </If>
                  <If when={data().users.weapons.total > 0}>
                    <View style={{ gap: SPACE_1 }}>
                      <Text style={{ fontSize: META, color: p().mutedInk }}>武器</Text>
                      <PagedLinksRow
                        scope="encyclopedia-detail-users-weapons"
                        paged={data().users.weapons}
                        onOpenLink={ctx.onOpenLink}
                        onPage={(page) => ctx.onUpdateState({ weaponPage: page })}
                      />
                    </View>
                  </If>
                </SectionCard>
              </If>
            </>
          }
        />
      )}
    </If>
  );
}

function ArtifactDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const artifact = () => ctx.detail().artifact;
  const detail = () => ctx.detail();
  const uniqueDomains = () => {
    const seen = new Set<string>();
    return (artifact()?.domains ?? []).filter((link) => {
      const key = link.name;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  };
  return (
    <If when={artifact()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <If when={data().effects.length > 0}>
            <SectionCard testID="encyclopedia-detail-set-effects" title="套装效果">
              <Each of={data().effects} key={(effect) => effect.label}>
                {(effect) => (
                  <View style={{ gap: SPACE_1 }}>
                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                      {effect().label}
                    </Text>
                    <Text style={{ fontSize: BODY, color: p().ink }}>
                      {effect().value}
                    </Text>
                  </View>
                )}
              </Each>
            </SectionCard>
          </If>
          <If when={data().pieces.length > 0}>
            <SectionCard testID="encyclopedia-detail-pieces" title="部位">
              <Each of={data().pieces} key={(piece) => piece.slot}>
                {(piece) => (
                  <NestedCard testID={`encyclopedia-artifact-piece-${piece().slot}`}>
                    <View
                      style={{
                        width: "100%",
                        minWidth: 0,
                        flexDirection: "row",
                        alignItems: "center",
                        gap: SPACE_2,
                      }}
                    >
                      <EntryImage
                        category="artifact-sets"
                        slug={detail().slug}
                        slot={piece().slot}
                        kind="slot"
                        size={40}
                        rarity={detail().archive?.rarity ?? null}
                        testID={`encyclopedia-artifact-piece-icon-${piece().slot}`}
                        accessibilityLabel={piece().title}
                      />
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "600",
                          color: p().ink,
                          flex: 1,
                          minWidth: 0,
                        }}
                      >
                        {piece().title}
                      </Text>
                    </View>
                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                      {piece().description}
                    </Text>
                  </NestedCard>
                )}
              </Each>
            </SectionCard>
          </If>
          <If when={uniqueDomains().length > 0}>
            <SectionCard testID="encyclopedia-detail-artifact-domains" title="产出秘境">
              <ChipRow
                chips={uniqueDomains().map((link) => ({
                  label: link.name,
                  testId: link.testId,
                  target: link,
                }))}
                onLink={ctx.onOpenLink}
              />
            </SectionCard>
          </If>
        </View>
      )}
    </If>
  );
}

function TextSection(props: {
  testID: string;
  title: string;
  lines: () => string[];
}) {
  return (
    <If when={props.lines().length > 0}>
      <SectionCard testID={props.testID} title={props.title}>
        <Each of={props.lines()} key="index">
          {(line) => (
            <Text style={{ fontSize: BODY, color: p().bodyInk }}>{`· ${line()}`}</Text>
          )}
        </Each>
      </SectionCard>
    </If>
  );
}

function DomainDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const domain = () => ctx.detail().domain;
  return (
    <If when={domain()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <SectionCard testID="encyclopedia-detail-schedule" title="开放与推荐">
            <If
              when={data().openDays}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  该秘境全天开放。
                </Text>
              }
            >
              <Text
                testID="encyclopedia-domain-days"
                style={{
                  fontSize: CONTROL,
                  fontWeight: "600",
                  color: p().ink,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {data().openDays ?? ""}
              </Text>
            </If>
            <If when={data().recommended}>
              <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                {data().recommended ?? ""}
              </Text>
            </If>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {data().metaLine}
            </Text>
          </SectionCard>
          <If when={data().rewards.length > 0}>
            <SectionCard testID="encyclopedia-detail-drops" title="掉落预览">
              <ChipRow chips={data().rewards} onLink={ctx.onOpenLink} />
            </SectionCard>
          </If>
          <If when={data().monsters.length > 0}>
            <SectionCard testID="encyclopedia-detail-monsters" title="敌人">
              <ChipRow chips={data().monsters} onLink={ctx.onOpenLink} />
            </SectionCard>
          </If>
          <TextSection
            testID="encyclopedia-detail-disorder"
            title="秘境效果"
            lines={() => ctx.detail().domain?.disorder ?? []}
          />
        </View>
      )}
    </If>
  );
}

function EnemyDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const enemy = () => ctx.detail().enemy;
  return (
    <If when={enemy()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <SectionCard testID="encyclopedia-detail-enemy-type" title="敌人类型">
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
              {data().typeLabel}
            </Text>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {data().categoryLine}
            </Text>
          </SectionCard>
          <TextSection
            testID="encyclopedia-detail-enemy-names"
            title="别名"
            lines={() => ctx.detail().enemy?.specialNames ?? []}
          />
          <TextSection
            testID="encyclopedia-detail-enemy-investigation"
            title="考察记录"
            lines={() => ctx.detail().enemy?.investigation ?? []}
          />
          <If when={data().rewards.length > 0}>
            <SectionCard testID="encyclopedia-detail-drops" title="掉落预览">
              <ChipRow chips={data().rewards} onLink={ctx.onOpenLink} />
            </SectionCard>
          </If>
        </View>
      )}
    </If>
  );
}

function FoodDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const food = () => ctx.detail().food;
  return (
    <If when={food()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <SectionCard testID="encyclopedia-detail-effect" title="食物效果">
            <Text style={{ fontSize: BODY, color: p().ink }}>{data().effect}</Text>
          </SectionCard>
          <If
            when={
              data().variants != null ||
              data().baseDish != null ||
              data().specialCharacter != null
            }
          >
            <SectionCard testID="encyclopedia-detail-quality" title="品质与配方">
              <If when={data().variants != null}>
                <Each of={data().variants ?? []} key={(variant) => variant.label}>
                  {(variant) => (
                    <NestedCard>
                      <Text
                        style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
                      >
                        {variant().label}
                      </Text>
                      <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                        {variant().effect}
                      </Text>
                      <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                        {variant().description}
                      </Text>
                    </NestedCard>
                  )}
                </Each>
              </If>
              <If when={data().baseDish}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>
                  {data().baseDish ?? ""}
                </Text>
              </If>
              <If when={data().specialCharacter}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>
                  {data().specialCharacter ?? ""}
                </Text>
              </If>
            </SectionCard>
          </If>
          <If when={data().ingredients.length > 0}>
            <SectionCard testID="encyclopedia-detail-ingredients" title="所需食材">
              <ChipRow chips={data().ingredients} onLink={ctx.onOpenLink} />
            </SectionCard>
          </If>
        </View>
      )}
    </If>
  );
}

function ProductLink(props: {
  link: LinkRef;
  onPress: () => void;
}) {
  return (
    <BaseButton
      testID={props.link.testId ?? undefined}
      accessibilityLabel={props.link.name}
      onPress={props.onPress}
      style={{
        minHeight: 36,
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        transitionProperty: "background-color",
        transitionDuration: motionMs(MOTION_HOVER_MS),
      }}
      hoverStyle={{ backgroundColor: p().cardHoverBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <EntryImage
        category={props.link.category}
        slug={props.link.slug}
        size={28}
        accessibilityLabel={props.link.name}
      />
      <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
        {props.link.name}
      </Text>
    </BaseButton>
  );
}

function CraftDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const craft = () => ctx.detail().craft;
  return (
    <If when={craft()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-recipe" title="合成配方">
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {data().resultCountLine}
          </Text>
          <If when={data().moraChip}>
            {(chip) => <ChipRow chips={[chip()]} onLink={ctx.onOpenLink} />}
          </If>
          <ChipRow chips={data().chips} onLink={ctx.onOpenLink} />
          <Each of={data().alternatives} key="index">
            {(alternative) => (
              <View style={{ gap: SPACE_1 }}>
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {alternative().title}
                </Text>
                <ChipRow chips={alternative().chips} onLink={ctx.onOpenLink} />
              </View>
            )}
          </Each>
          <If when={data().product}>
            {(product) => (
              <View style={{ gap: SPACE_1 }}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>产物</Text>
                <ProductLink
                  link={product()}
                  onPress={() =>
                    ctx.onOpenLink({
                      ...product(),
                      name: product().name,
                      trailName: product().trailName ?? product().name,
                    })
                  }
                />
              </View>
            )}
          </If>
        </SectionCard>
      )}
    </If>
  );
}

function splitRewardLine(line: string): { prefix: string; amount: string } {
  const match = line.match(/^(.*?)(\d+\s*原石)$/);
  return match ? { prefix: match[1], amount: match[2] } : { prefix: line, amount: "" };
}

function AchievementDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const achievement = () => ctx.detail().achievement;
  return (
    <If when={achievement()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-achievement" title="成就信息">
          <If when={data().group}>
            {(group) => (
              <View style={{ gap: SPACE_1 }}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>所属合辑</Text>
                <ProductLink
                  link={group()}
                  onPress={() =>
                    ctx.onOpenLink({
                      ...group(),
                      name: group().name,
                      trailName: group().trailName ?? group().name,
                    })
                  }
                />
              </View>
            )}
          </If>
          <View
            testID="encyclopedia-achievement-reward"
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_1,
              minWidth: 0,
            }}
          >
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {splitRewardLine(data().rewardLine).prefix}
            </Text>
            <If when={splitRewardLine(data().rewardLine).amount}>
              <EntryImage
                category="materials"
                slug="primogem"
                kind="entry"
                size={18}
                rarity={5}
                testID="encyclopedia-achievement-reward-icon"
                accessibilityLabel="原石"
              />
              <Text
                testID="encyclopedia-achievement-reward-amount"
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {splitRewardLine(data().rewardLine).amount}
              </Text>
            </If>
          </View>
          <If when={data().hidden}>
            <PillBadge testID="encyclopedia-detail-hidden" label="隐藏成就" tone="highlight" />
          </If>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {data().stageLine}
          </Text>
        </SectionCard>
      )}
    </If>
  );
}

function AchievementGroupDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const group = () => ctx.detail().achievementGroup;
  return (
    <If when={group()}>
      {(data) => (
        <SectionCard testID="encyclopedia-detail-achievement-group" title="合辑成就">
          <If when={data().rewardLine}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {data().rewardLine ?? ""}
            </Text>
          </If>
          <If when={data().members.total > 0}>
            <PagedLinksRow
              scope="encyclopedia-detail-members"
              paged={data().members}
              onOpenLink={ctx.onOpenLink}
              onPage={(page) => ctx.onUpdateState({ memberPage: page })}
            />
          </If>
        </SectionCard>
      )}
    </If>
  );
}

export function DetailView(props: DetailViewProps) {
  const detail = () => props.detail();
  const category = () => detail().category;
  return (
    <View
      testID={`encyclopedia-detail-${category()}-${detail().slug}`}
      style={{ gap: SPACE_3, width: "100%", minWidth: 0 }}
    >
      <If
        when={detail().ok}
        else={
          <>
            <BackBar ctx={props} />
            <EmptyState
              title="资料暂不可用"
              message={detail().error ?? "无法读取该资料详情。"}
            />
          </>
        }
      >
        <BackBar ctx={props} />
        <ArchiveCard ctx={props} />
        <If when={category() === "characters"}>
          <CharacterDetail ctx={props} />
        </If>
        <If when={category() === "weapons"}>
          <WeaponDetail ctx={props} />
        </If>
        <If when={category() === "materials"}>
          <MaterialDetail ctx={props} />
        </If>
        <If when={category() === "artifact-sets"}>
          <ArtifactDetail ctx={props} />
        </If>
        <If when={category() === "domains"}>
          <DomainDetail ctx={props} />
        </If>
        <If when={category() === "enemies"}>
          <EnemyDetail ctx={props} />
        </If>
        <If when={category() === "foods"}>
          <FoodDetail ctx={props} />
        </If>
        <If when={category() === "crafts"}>
          <CraftDetail ctx={props} />
        </If>
        <If when={category() === "achievements"}>
          <AchievementDetail ctx={props} />
        </If>
        <If when={category() === "achievement-groups"}>
          <AchievementGroupDetail ctx={props} />
        </If>
      </If>
    </View>
  );
}
