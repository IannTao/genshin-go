//! The TSX application root, kept under `ui/` while the thin repository-root
//! `App.tsx` remains NSH's conventional entry module.
import { Window } from "nsh/desktop";
import { AppShell } from "./shell/AppShell";

export function App() {
  return (
    <Window id="main">
      <AppShell />
    </Window>
  );
}
