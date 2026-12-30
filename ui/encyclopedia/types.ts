//! Local UI state types for the encyclopedia page; bridge contracts come from `genshin-go/native`.

import type { EncyclopediaDetailState } from "genshin-go/native";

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

export interface LinkTarget {
  category: string;
  slug: string;
}

export interface DetailState extends EncyclopediaDetailState {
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

export function emptyFilters() {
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
