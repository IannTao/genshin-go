//! Thin typed wrapper around the Rust `EncyclopediaBridge` native module.

import { EncyclopediaBridge } from "genshin-go/native";
import type {
  BrowseResponse,
  DetailResponse,
  DetailState,
  EncyclopediaFilters,
  EncyclopediaIconRequest,
  EncyclopediaSort,
  EncyclopediaTabKey,
  LinkTarget,
  SearchGroupResponse,
  SearchResponse,
  StatusResponse,
  UpdateReceipt,
} from "./types";

export function encyclopediaStatus(): StatusResponse {
  return EncyclopediaBridge.status() as StatusResponse;
}

export function retryEncyclopedia(): StatusResponse {
  return EncyclopediaBridge.retry() as StatusResponse;
}

export function refreshEncyclopedia(): Promise<UpdateReceipt> {
  return EncyclopediaBridge.refresh() as Promise<UpdateReceipt>;
}

export function resetEncyclopediaCache(): UpdateReceipt {
  return EncyclopediaBridge.resetCache() as UpdateReceipt;
}

export function browseEncyclopedia(request: {
  tab: EncyclopediaTabKey;
  filters: EncyclopediaFilters;
  page: number;
  pageSize?: number;
  sort?: EncyclopediaSort;
  uid?: string | null;
}): BrowseResponse {
  return EncyclopediaBridge.browse({
    ...request,
    sort: request.sort ?? "rarity",
    pageSize: request.pageSize ?? 24,
  }) as BrowseResponse;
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
  uid?: string | null,
): DetailResponse {
  return EncyclopediaBridge.detail({ ...target, state, uid: uid ?? null }) as DetailResponse;
}

export function loadEncyclopediaIcon(
  request: EncyclopediaIconRequest,
): Promise<string | null> {
  return EncyclopediaBridge.icon(request) as Promise<string | null>;
}
