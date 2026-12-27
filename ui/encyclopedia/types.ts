//! Typed projections crossed between the Rust encyclopedia bridge and TSX.

export type EncyclopediaCategoryKey =
  | "characters"
  | "weapons"
  | "artifact-sets"
  | "materials"
  | "domains"
  | "enemies"
  | "achievements"
  | "achievement-groups"
  | "foods"
  | "crafts";

export type EncyclopediaTabKey =
  | "characters"
  | "weapons"
  | "artifacts"
  | "materials"
  | "domains"
  | "enemies"
  | "foods"
  | "crafts"
  | "achievements";

export type EncyclopediaSort = "rarity" | "owned" | "name";
export type EncyclopediaView = "grid" | "table";
export type CharacterTab = "stats" | "talents" | "constellations" | "materials";
export type TalentCostView = "summary" | "staged";
export type WeaponAppearance = "initial" | "ascension";

export interface EncyclopediaTabMeta {
  key: EncyclopediaTabKey;
  label: string;
  unit: string;
  category: EncyclopediaCategoryKey;
}

export interface StatusResponse {
  available: boolean;
  error?: string;
  gameVersion: string;
  generatedAt?: string;
  tabs: EncyclopediaTabMeta[];
  source?: string;
  sourceLabel?: string;
  checkedAt?: string | null;
  fetchedAt?: string | null;
  warning?: string | null;
  updating?: boolean;
}

export interface UpdateReceipt {
  ok: boolean;
  message: string;
  status: StatusResponse;
}

export interface FilterOption {
  value: string;
  label: string;
}

export interface FilterGroup {
  field: string;
  label: string;
  testId: string;
  options: FilterOption[];
}

export interface EncyclopediaFilters {
  element?: string;
  weapon?: string;
  rarity?: string;
  kind?: string;
  set?: string;
  purpose?: string;
  openDay?: string;
  group?: string;
  owned?: boolean;
  completed?: boolean;
}

export interface EncyclopediaCard {
  category: EncyclopediaCategoryKey;
  categoryLabel: string;
  slug: string;
  name: string;
  plainName: string;
  facts: string;
  rarity: number | null;
  blurb: string;
  blurbFull: string;
  owned: boolean;
  completed: boolean;
  ownedLabel?: string | null;
}

export interface SearchEntry {
  category: EncyclopediaCategoryKey;
  categoryLabel: string;
  slug: string;
  name: string;
  plainName: string;
  facts: string;
  rarity: number | null;
}

export interface BrowseResponse {
  available: boolean;
  error?: string;
  tab?: EncyclopediaTabKey;
  label?: string;
  unit?: string;
  total?: number;
  page?: number;
  pageCount?: number;
  pageSize?: number;
  sort?: EncyclopediaSort;
  cards?: EncyclopediaCard[];
  filterGroups?: FilterGroup[];
  hasFilters?: boolean;
  summary?: string[];
  ownedScope?: boolean;
}

export interface SearchGroup {
  key: EncyclopediaTabKey;
  label: string;
  total: number;
  entries: SearchEntry[];
}

export interface SearchResponse {
  available: boolean;
  error?: string;
  query: string;
  total: number;
  summary: string;
  groups: SearchGroup[];
}

export interface SearchGroupResponse {
  available: boolean;
  error?: string;
  key?: EncyclopediaTabKey;
  label?: string;
  total?: number;
  entries?: SearchEntry[];
}

export interface LinkTarget {
  category: EncyclopediaCategoryKey;
  slug: string;
}

export interface LinkRef extends LinkTarget {
  name: string;
  trailName?: string;
  testId?: string | null;
}

export interface ChipRef {
  label: string;
  testId?: string | null;
  target?: LinkRef | null;
  rarity?: number | null;
}

export interface OwnershipProjection {
  owned: boolean;
  ownedLabel: string | null;
  completed: boolean;
  level?: number;
  constellation?: number;
  count?: number;
  quantity?: number;
  completedCount?: number;
  memberCount?: number;
}

export interface ArchiveProjection {
  name: string;
  rarity: number | null;
  facts: string;
  blurb: string;
  category: EncyclopediaCategoryKey;
  slug: string;
  ownedLabel?: string | null;
  completed?: boolean;
}

export interface StatProjection {
  ok: boolean;
  error?: string;
  hp?: string;
  attack?: string;
  defense?: string;
  critRate?: string;
  critDamage?: string;
  specialized?: string;
  secondary?: string;
}

export interface AscensionGroup {
  phase: number;
  label: string;
  chips: ChipRef[];
}

export interface TalentRow {
  label: string;
  value: string;
}

export interface TalentGroup {
  name: string;
  iconName: string;
  description: string;
  rows: TalentRow[];
  error: string | null;
}

export interface PassiveProjection {
  name: string;
  iconName: string;
  description: string;
}

export interface ConstellationProjection {
  level: number;
  title: string;
  description: string;
  iconName: string;
}

export interface TravelerElementOption {
  key: string;
  label: string;
  selected: boolean;
}

export interface CharacterProjection {
  levelCaps: number[];
  level: number;
  phase: number;
  stats: StatProjection;
  elements: TravelerElementOption[];
  selectedElement?: string | null;
  talents: {
    level: number;
    empty: boolean;
    groups: TalentGroup[];
    passives: PassiveProjection[];
  };
  ascension: AscensionGroup[] | null;
  talentCosts: AscensionGroup[];
  talentCostSummary: ChipRef[];
  constellations: ConstellationProjection[];
}

export interface RefinementProjection {
  ok: boolean;
  error?: string;
  description?: string;
  values?: string[];
}

export interface WeaponProjection {
  levelCaps: number[];
  level: number;
  phase: number;
  rank: number;
  stats: StatProjection;
  refinement: RefinementProjection;
  ascension: AscensionGroup[] | null;
}

export interface ArtifactPieceProjection {
  slot: string;
  title: string;
  description: string;
}

export interface ArtifactProjection {
  effects: { label: string; value: string }[];
  pieces: ArtifactPieceProjection[];
  domains: LinkRef[];
}

export interface PagedLinks {
  total: number;
  page: number;
  pageSize: number;
  pageCount: number;
  entries: LinkRef[];
}

export interface MaterialProjection {
  sources: string[];
  domain: {
    has: boolean;
    link?: LinkRef | null;
    name?: string;
    days?: string | null;
  };
  recipe: {
    has: boolean;
    moraLine?: string;
    moraChip?: ChipRef | null;
    chips?: ChipRef[];
  };
  users: {
    empty: boolean;
    characters: PagedLinks;
    weapons: PagedLinks;
  };
}

export interface DomainProjection {
  openDays: string | null;
  recommended: string | null;
  metaLine: string;
  rewards: ChipRef[];
  monsters: ChipRef[];
  disorder: string[];
}

export interface EnemyProjection {
  typeLabel: string;
  categoryLine: string;
  specialNames: string[];
  investigation: string[];
  rewards: ChipRef[];
}

export interface FoodProjection {
  effect: string;
  variants: { label: string; effect: string; description: string }[] | null;
  baseDish: string | null;
  specialCharacter: string | null;
  ingredients: ChipRef[];
}

export interface CraftProjection {
  resultCountLine: string;
  moraLine: string;
  moraChip?: ChipRef | null;
  chips: ChipRef[];
  alternatives: { title: string; chips: ChipRef[] }[];
  product: LinkRef | null;
}

export interface AchievementProjection {
  group: LinkRef | null;
  rewardLine: string;
  hidden: boolean;
  stageLine: string;
}

export interface AchievementGroupProjection {
  members: PagedLinks;
  rewardLine: string | null;
}

export interface DetailResponse {
  available: boolean;
  ok: boolean;
  error?: string;
  category: EncyclopediaCategoryKey | "";
  categoryLabel: string;
  slug: string;
  plainName: string;
  trailText?: string;
  archive?: ArchiveProjection;
  ownership: OwnershipProjection;
  character?: CharacterProjection;
  weapon?: WeaponProjection;
  artifact?: ArtifactProjection;
  material?: MaterialProjection;
  domain?: DomainProjection;
  enemy?: EnemyProjection;
  food?: FoodProjection;
  craft?: CraftProjection;
  achievement?: AchievementProjection;
  achievementGroup?: AchievementGroupProjection;
}

export interface DetailState {
  level: number;
  phase: number;
  rank: number;
  talentLevel: number;
  memberPage: number;
  characterPage: number;
  weaponPage: number;
  element: string;
  characterTab: CharacterTab;
  talentCostView: TalentCostView;
  weaponAppearance: WeaponAppearance;
}

export interface EncyclopediaRouteEntry {
  target: LinkTarget;
  trailName?: string;
  state: DetailState;
}

export type EncyclopediaIconKind =
  | "entry"
  | "slot"
  | "side"
  | "ascension"
  | "gacha"
  | "ability";

export interface EncyclopediaIconRequest {
  category: EncyclopediaCategoryKey;
  slug: string;
  kind?: EncyclopediaIconKind;
  slot?: string;
  iconName?: string;
  element?: string;
  configId?: string;
}

export function createDetailState(): DetailState {
  return {
    level: 1,
    phase: 0,
    rank: 1,
    talentLevel: 1,
    memberPage: 0,
    characterPage: 0,
    weaponPage: 0,
    element: "Anemo",
    characterTab: "stats",
    talentCostView: "summary",
    weaponAppearance: "initial",
  };
}

export function emptyFilters(): EncyclopediaFilters {
  return {};
}

export function categoryLabelFor(category: string): string {
  switch (category) {
    case "characters":
      return "角色";
    case "weapons":
      return "武器";
    case "artifact-sets":
      return "圣遗物";
    case "materials":
      return "材料";
    case "domains":
      return "秘境";
    case "enemies":
      return "敌人";
    case "achievements":
      return "成就";
    case "achievement-groups":
      return "成就合辑";
    case "foods":
      return "食物";
    case "crafts":
      return "合成";
    default:
      return "资料";
  }
}

export function tabKeyForCategory(category: string): EncyclopediaTabKey {
  switch (category) {
    case "characters":
      return "characters";
    case "weapons":
      return "weapons";
    case "artifact-sets":
      return "artifacts";
    case "materials":
      return "materials";
    case "domains":
      return "domains";
    case "enemies":
      return "enemies";
    case "achievements":
    case "achievement-groups":
      return "achievements";
    case "foods":
      return "foods";
    case "crafts":
      return "crafts";
    default:
      return "characters";
  }
}
