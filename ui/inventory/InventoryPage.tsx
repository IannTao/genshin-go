//! TSX inventory warehouse page entry.
//!
//! All state, derived invalidation and async request guarding live in the
//! `InventoryWorkspace` deep module; this file only keeps the public page
//! component name used by the shell and fixtures.

import { InventoryWorkspace } from "./InventoryWorkspace";
import type { InventoryWorkspaceProps } from "./workspace";

export type InventoryPageProps = InventoryWorkspaceProps;

export function InventoryPage(props: InventoryPageProps) {
  return <InventoryWorkspace {...props} />;
}
