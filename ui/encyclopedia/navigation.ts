//! Cross-page navigation protocol into the TSX game library.
//!
//! Other TSX pages import `openEncyclopediaDetail` (or consume the context)
//! to jump straight to one entity detail from a wish record, inventory item or
//! owned character. The shell records the origin page and restores it when the
//! detail back stack exits, while each source page's own mounted state keeps
//! its selected category and filters intact.

import { context } from "nsh";
import type { PageKey } from "../shell/navigation";
import type { LinkTarget } from "./types";

export interface OpenEncyclopediaOptions {
  /** Page to restore when back exits the detail route; defaults to the current page. */
  origin?: PageKey;
  /** Optional plain display name shown in the detail trail before the projection arrives. */
  trailName?: string;
}

export interface EncyclopediaNavigation {
  openDetail(target: LinkTarget, options?: OpenEncyclopediaOptions): void;
}

let activeNavigation: EncyclopediaNavigation | null = null;

/** Registers the shell-owned navigator; called once while the shell mounts. */
export function registerEncyclopediaNavigation(
  navigation: EncyclopediaNavigation | null,
): void {
  activeNavigation = navigation;
}

/** Stable entry point for other TSX pages to open one encyclopedia detail. */
export function openEncyclopediaDetail(
  target: LinkTarget,
  options?: OpenEncyclopediaOptions,
): void {
  activeNavigation?.openDetail(target, options);
}

/** Context form available to shell descendants. */
export const EncyclopediaNavigationContext = context<EncyclopediaNavigation>({
  openDetail: (target, options) => openEncyclopediaDetail(target, options),
});
