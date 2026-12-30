//! Persistent browse/search state for the game library page.

import { signal, type Signal } from "nsh";
import type { EncyclopediaFilters, EncyclopediaSearchEntry as SearchEntry } from "genshin-go/native";
import {
  emptyFilters,
  type EncyclopediaSort,
  type EncyclopediaTabKey,
  type EncyclopediaView,
} from "./types";

export interface EncyclopediaBrowseState {
  tab: Signal<EncyclopediaTabKey>;
  query: Signal<string>;
  filters: Signal<EncyclopediaFilters>;
  filterOpen: Signal<boolean>;
  page: Signal<number>;
  expandedGroups: Signal<Partial<Record<EncyclopediaTabKey, SearchEntry[]>>>;
  view: Signal<EncyclopediaView>;
  sort: Signal<EncyclopediaSort>;
  expanded: Signal<boolean>;
}

/** Creates shell-owned signals so filters and search survive page switches. */
export function createEncyclopediaBrowseState(): EncyclopediaBrowseState {
  return {
    tab: signal<EncyclopediaTabKey>("characters"),
    query: signal(""),
    filters: signal<EncyclopediaFilters>(emptyFilters()),
    filterOpen: signal(false),
    page: signal(0),
    expandedGroups: signal<Partial<Record<EncyclopediaTabKey, SearchEntry[]>>>({}),
    view: signal<EncyclopediaView>("grid"),
    sort: signal<EncyclopediaSort>("rarity"),
    expanded: signal(false),
  };
}
