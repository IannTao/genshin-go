//! Game library detail projections: live character/weapon calculations,
//! cross-link chips and the nested back stack.

import { Text, View } from "nsh";
import {
  AlertBanner,
  PropertyRow,
  Button,
  EmptyState,
  Icon,
  Pagination,
  RarityBadge,
  SegmentedControl,
  SelectControl,
} from "../design/components";
import { ICON_CHEVRON_RIGHT } from "../design/icons";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, DETAIL_TITLE, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { PAGES } from "../shell/navigation";
import {
  ChipRow,
  EntryImage,
  LinkChip,
  NestedCard,
  SectionCard,
  SplitColumns,
} from "./parts";
import type {
  AscensionGroup,
  DetailResponse,
  DetailState,
  EncyclopediaRouteEntry,
  LinkRef,
  PagedLinks,
} from "./types";
import { categoryLabelFor } from "./types";

const LEVELS: readonly number[] = Array.from({ length: 90 }, (_, index) => index + 1);
const TALENT_LEVELS: readonly number[] = [
  1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const REFINEMENT_RANKS: readonly number[] = [1, 2, 3, 4, 5];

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
  onBack: () => void;
  onOpenLink: (link: LinkRef) => void;
  onUpdateState: (patch: Partial<DetailState>) => void;
}

function BackBar(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const label = () => {
    const stack = ctx.stack();
    if (stack.length > 1) return "返回上一级";
    const origin = ctx.origin();
    if (origin) return `返回${PAGES[origin].label}`;
    return "返回资料库列表";
  };
  const segments = () => {
    const stack = ctx.stack();
    const origin = ctx.origin();
    const detail = ctx.detail();
    const result: string[] = [origin ? PAGES[origin].label : "资料库列表"];
    stack.forEach((entry, index) => {
      const name =
        entry.trailName ??
        (index === stack.length - 1 ? detail.plainName : "") ??
        "";
      result.push(`${categoryLabelFor(entry.target.category)} ${name}`.trim());
    });
    return result;
  };
  return (
    <View
      testID="encyclopedia-detail-bar"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <Button
        label={label()}
        variant="secondary"
        testID="encyclopedia-detail-back"
        onPress={ctx.onBack}
      />
      <View
        testID="encyclopedia-detail-trail"
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_1,
          minWidth: 0,
        }}
      >
        <Each of={segments()} key="index">
          {(segment, index) => (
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
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  minWidth: 0,
                }}
              >
                {segment()}
              </Text>
            </View>
          )}
        </Each>
      </View>
    </View>
  );
}

function ArchiveCard(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  return (
    <SectionCard testID="encyclopedia-detail-archive" title="档案">
      <View
        style={{
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_3,
          minWidth: 0,
        }}
      >
        <If when={ctx.detail().archive}>
          {(archive) => (
            <EntryImage
              category={archive().category}
              slug={archive().slug}
              size={72}
              rarity={archive().rarity}
              accessibilityLabel={`${archive().name}${archive().rarity != null ? ` · ${archive().rarity} 星` : ""}`}
            />
          )}
        </If>
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Text
              style={{
                fontSize: DETAIL_TITLE,
                fontWeight: "600",
                color: p().ink,
                minWidth: 0,
              }}
            >
              {ctx.detail().archive?.name ?? ctx.detail().plainName}
            </Text>
            <If when={ctx.detail().archive?.rarity != null}>
              <RarityBadge rarity={ctx.detail().archive?.rarity ?? 0} />
            </If>
          </View>
          <If when={(ctx.detail().archive?.facts ?? "").length > 0}>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {ctx.detail().archive?.facts ?? ""}
            </Text>
          </If>
          <If when={(ctx.detail().archive?.blurb ?? "").length > 0}>
            <Text style={{ fontSize: BODY, color: p().ink }}>
              {ctx.detail().archive?.blurb ?? ""}
            </Text>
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
  return (
    <SectionCard testID={props.testID} title={props.title}>
      <If
        when={props.groups != null && props.groups.length > 0}
        else={
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>暂无材料数据</Text>
        }
      >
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
      </If>
    </SectionCard>
  );
}

function CharacterDetail(props: { ctx: DetailViewProps }) {
  const ctx = props.ctx;
  const character = () => ctx.detail().character;
  return (
    <If when={character()}>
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
          <SplitColumns
            columns={ctx.columns}
            left={
              <SectionCard testID="encyclopedia-detail-talents" title="天赋与倍率">
                <If
                  when={!data().talents.empty}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      暂无天赋资料
                    </Text>
                  }
                >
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
                    {(group) => (
                      <NestedCard>
                        <Text
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                          }}
                        >
                          {group().name}
                        </Text>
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
                    {(passive) => (
                      <NestedCard>
                        <Text
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                          }}
                        >
                          {`固有天赋 · ${passive().name}`}
                        </Text>
                        <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                          {passive().description}
                        </Text>
                      </NestedCard>
                    )}
                  </Each>
                </If>
              </SectionCard>
            }
            right={
              <CostSection
                testID="encyclopedia-detail-ascension-materials"
                title="突破材料"
                groups={data().ascension}
                onLink={ctx.onOpenLink}
              />
            }
          />
          <SectionCard testID="encyclopedia-detail-constellations" title="命座">
            <If
              when={data().constellations.length > 0}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>暂无命座资料</Text>
              }
            >
              <Each of={data().constellations} key={(item) => item.title}>
                {(item) => (
                  <NestedCard>
                    <Text
                      style={{
                        fontSize: CONTROL,
                        fontWeight: "600",
                        color: p().ink,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {item().title}
                    </Text>
                    <Text style={{ fontSize: BODY, color: p().bodyInk }}>
                      {item().description}
                    </Text>
                  </NestedCard>
                )}
              </Each>
            </If>
          </SectionCard>
        </View>
      )}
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
                groups={data().ascension}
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
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
        <Each of={props.paged.entries} key={(link) => `${link.category}-${link.slug}`}>
          {(link) => (
            <LinkChip
              label={link().name}
              testID={link().testId}
              onPress={() => props.onOpenLink(link())}
            />
          )}
        </Each>
      </View>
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
              <SectionCard testID="encyclopedia-detail-sources" title="获取来源">
                <If
                  when={data().sources.length > 0}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      暂无来源资料
                    </Text>
                  }
                >
                  <Each of={data().sources} key="index">
                    {(source) => (
                      <Text style={{ fontSize: META, color: p().mutedInk }}>
                        {`· ${source()}`}
                      </Text>
                    )}
                  </Each>
                </If>
              </SectionCard>
              <SectionCard testID="encyclopedia-detail-domain" title="对应秘境">
                <If
                  when={data().domain.has}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      该材料不来自秘境掉落。
                    </Text>
                  }
                >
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
                      <LinkChip
                        label={link().name}
                        testID={link().testId}
                        onPress={() => ctx.onOpenLink(link())}
                      />
                    )}
                  </If>
                  <If when={data().domain.days}>
                    <Text
                      testID="encyclopedia-material-days"
                      style={{ fontSize: BODY, color: p().bodyInk, fontVariant: ["tabular-nums"] }}
                    >
                      {data().domain.days ?? ""}
                    </Text>
                  </If>
                </If>
              </SectionCard>
            </>
          }
          right={
            <>
              <SectionCard testID="encyclopedia-detail-recipe" title="合成配方">
                <If
                  when={data().recipe.has}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      该材料没有合成配方。
                    </Text>
                  }
                >
                  <Text
                    style={{
                      fontSize: META,
                      color: p().mutedInk,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {data().recipe.moraLine ?? ""}
                  </Text>
                  <ChipRow chips={data().recipe.chips ?? []} onLink={ctx.onOpenLink} />
                </If>
              </SectionCard>
              <SectionCard testID="encyclopedia-detail-users" title="适用角色与武器">
                <If
                  when={!data().users.empty}
                  else={
                    <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                      暂未收录适用角色或武器。
                    </Text>
                  }
                >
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
                </If>
              </SectionCard>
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
  return (
    <If when={artifact()}>
      {(data) => (
        <View style={{ gap: SPACE_3, minWidth: 0 }}>
          <SectionCard testID="encyclopedia-detail-set-effects" title="套装效果">
            <Each of={data().effects} key={(effect) => effect.label}>
              {(effect) => (
                <View style={{ gap: SPACE_1 }}>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>
                    {effect().label}
                  </Text>
                  <Text style={{ fontSize: BODY, color: p().ink }}>{effect().value}</Text>
                </View>
              )}
            </Each>
          </SectionCard>
          <SectionCard testID="encyclopedia-detail-pieces" title="部位">
            <Each of={data().pieces} key={(piece) => piece.title}>
              {(piece) => (
                <NestedCard>
                  <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
                    {piece().title}
                  </Text>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>
                    {piece().description}
                  </Text>
                </NestedCard>
              )}
            </Each>
          </SectionCard>
          <SectionCard testID="encyclopedia-detail-artifact-domains" title="产出秘境">
            <If
              when={data().domains.length > 0}
              else={
                <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                  暂无秘境产出记录。
                </Text>
              }
            >
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                <Each of={data().domains} key={(link) => link.slug}>
                  {(link) => (
                    <LinkChip
                      label={link().name}
                      testID={link().testId}
                      onPress={() => ctx.onOpenLink(link())}
                    />
                  )}
                </Each>
              </View>
            </If>
          </SectionCard>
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
    <SectionCard testID={props.testID} title={props.title}>
      <If
        when={props.lines().length > 0}
        else={<Text style={{ fontSize: BODY, color: p().mutedInk }}>暂无说明</Text>}
      >
        <Each of={props.lines()} key="index">
          {(line) => (
            <Text style={{ fontSize: BODY, color: p().bodyInk }}>{`· ${line()}`}</Text>
          )}
        </Each>
      </If>
    </SectionCard>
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
          <SectionCard testID="encyclopedia-detail-drops" title="掉落预览">
            <ChipRow
              chips={data().rewards}
              onLink={ctx.onOpenLink}
              emptyText="暂无掉落资料"
            />
          </SectionCard>
          <SectionCard testID="encyclopedia-detail-monsters" title="敌人">
            <ChipRow
              chips={data().monsters}
              onLink={ctx.onOpenLink}
              emptyText="暂无敌人资料"
            />
          </SectionCard>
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
          <If when={data().specialNames.length > 0}>
            <TextSection
              testID="encyclopedia-detail-enemy-names"
              title="别名"
              lines={() => ctx.detail().enemy?.specialNames ?? []}
            />
          </If>
          <TextSection
            testID="encyclopedia-detail-enemy-investigation"
            title="考察记录"
            lines={() => ctx.detail().enemy?.investigation ?? []}
          />
          <SectionCard testID="encyclopedia-detail-drops" title="掉落预览">
            <ChipRow
              chips={data().rewards}
              onLink={ctx.onOpenLink}
              emptyText="暂无掉落资料"
            />
          </SectionCard>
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
          <SectionCard testID="encyclopedia-detail-ingredients" title="所需食材">
            <ChipRow
              chips={data().ingredients}
              onLink={ctx.onOpenLink}
              emptyText="暂无条目"
            />
          </SectionCard>
        </View>
      )}
    </If>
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
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {data().moraLine}
          </Text>
          <ChipRow
            chips={data().chips}
            onLink={ctx.onOpenLink}
            emptyText="暂无条目"
          />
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
                <ChipRow
                  chips={alternative().chips}
                  onLink={ctx.onOpenLink}
                  emptyText="暂无条目"
                />
              </View>
            )}
          </Each>
          <If when={data().product}>
            {(product) => (
              <View style={{ gap: SPACE_1 }}>
                <Text style={{ fontSize: META, color: p().mutedInk }}>产物</Text>
                <LinkChip
                  label={product().name}
                  testID={product().testId}
                  onPress={() => ctx.onOpenLink(product())}
                />
              </View>
            )}
          </If>
        </SectionCard>
      )}
    </If>
  );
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
                <LinkChip
                  label={group().name}
                  testID={group().testId}
                  onPress={() => ctx.onOpenLink(group())}
                />
              </View>
            )}
          </If>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {data().rewardLine}
          </Text>
          <If when={data().hidden}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>隐藏成就</Text>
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
          <If
            when={data().members.total > 0}
            else={
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>暂无成就资料</Text>
            }
          >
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
