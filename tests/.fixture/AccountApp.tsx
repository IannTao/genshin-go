// TSX application shell mounted over the isolated fixture runtime.
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureHost } from "genshin-go/native";
import { AppShell } from "../../ui/shell/AppShell";

function AccountFixtureApp() {
  return (
    <Window id="main">
      <FixtureHost>
        <AppShell />
      </FixtureHost>
    </Window>
  );
}

mount(() => <AccountFixtureApp />);
