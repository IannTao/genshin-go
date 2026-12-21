// TSX application shell mounted over the isolated profile fixture runtime.
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { ProfileHost } from "genshin-go/native";
import { AppShell } from "../../ui/shell/AppShell";

function ProfileFixtureApp() {
  return (
    <Window id="main">
      <ProfileHost>
        <AppShell />
      </ProfileHost>
    </Window>
  );
}

mount(() => <ProfileFixtureApp />);
