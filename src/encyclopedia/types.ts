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
  tabs: EncyclopediaTabMeta[];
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
  cards?: EncyclopediaCard[];
  filterGroups?: FilterGroup[];
  hasFilters?: boolean;
  summary?: string[];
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
}

export interface ArchiveProjection {
  name: string;
  rarity: number | null;
  facts: string;
  blurb: string;
  category: EncyclopediaCategoryKey;
  slug: string;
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
  description: string;
  rows: TalentRow[];
  error: string | null;
}

export interface CharacterProjection {
  levelCaps: number[];
  level: number;
  phase: number;
  stats: StatProjection;
  talents: {
    level: number;
    empty: boolean;
    groups: TalentGroup[];
    passives: { name: string; description: string }[];
  };
  ascension: AscensionGroup[] | null;
  constellations: { title: string; description: string }[];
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

export interface ArtifactProjection {
  effects: { label: string; value: string }[];
  pieces: { title: string; description: string }[];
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
}

export interface EncyclopediaRouteEntry {
  target: LinkTarget;
  trailName?: string;
  state: DetailState;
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
