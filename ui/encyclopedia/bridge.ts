//! Thin typed wrapper around the Rust `EncyclopediaBridge` native module.

import { EncyclopediaBridge } from "genshin-go/native";
import type {
  BrowseResponse,
  DetailResponse,
  DetailState,
  EncyclopediaCategoryKey,
  EncyclopediaFilters,
  EncyclopediaTabKey,
  LinkTarget,
  SearchGroupResponse,
  SearchResponse,
  StatusResponse,
} from "./types";

export function encyclopediaStatus(): StatusResponse {
  return EncyclopediaBridge.status() as StatusResponse;
}

export function retryEncyclopedia(): StatusResponse {
  return EncyclopediaBridge.retry() as StatusResponse;
}

export function browseEncyclopedia(
  tab: EncyclopediaTabKey,
  filters: EncyclopediaFilters,
  page: number,
  pageSize = 8,
): BrowseResponse {
  return EncyclopediaBridge.browse({ tab, filters, page, pageSize }) as BrowseResponse;
}

export function searchEncyclopedia(query: string): SearchResponse {
  return EncyclopediaBridge.search({ query }) as SearchResponse;
}

export function searchEncyclopediaGroup(
  query: string,
  key: EncyclopediaTabKey,
): SearchGroupResponse {
  return EncyclopediaBridge.searchGroup({ query, key }) as SearchGroupResponse;
}

export function detailEncyclopedia(
  target: LinkTarget,
  state: DetailState,
): DetailResponse {
  return EncyclopediaBridge.detail({ ...target, state }) as DetailResponse;
}

export function loadEncyclopediaIcon(
  category: EncyclopediaCategoryKey,
  slug: string,
): Promise<string | null> {
  return EncyclopediaBridge.icon(category, slug) as Promise<string | null>;
}
