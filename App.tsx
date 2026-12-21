import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { AppShell } from "./src/shell/AppShell";

function App() {
  return (
    <Window id="main">
      <AppShell />
    </Window>
  );
}

mount(() => <App />);
