// TSX application root with the shell gated on the native runtime handshake.
import { View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { ProfileHost } from "genshin-go/native";
import { AppShell } from "../../ui/shell/AppShell";

function ShellGate(props: { ready: () => boolean }) {
  return (
    <If when={props.ready()}>
      {() => <AppShell />}
    </If>
  );
}

function ProfileFixtureApp() {
  const ready = signal(false);
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <ProfileHost onReady={() => ready.set(true)} />
        <ShellGate ready={() => ready()} />
      </View>
    </Window>
  );
}

mount(() => <ProfileFixtureApp />);
