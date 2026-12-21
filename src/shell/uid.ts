//! Shared UID context consumed by TSX pages mounted in the shell.

import { context, type Accessor } from "nsh";

/** The currently selected game UID, or null when no UID is selected. */
export const UidContext = context<Accessor<string | null>>(() => null);
