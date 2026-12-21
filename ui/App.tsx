// TSX application root with the shell gated on the native runtime handshake.
import { View, signal } from "nsh";
import { Window } from "nsh/desktop";
import { BridgeHost } from "genshin-go/native";
import { AppShell } from "./shell/AppShell";

function ShellGate(props: { ready: () => boolean }) {
  return (
    <If when={props.ready()}>
      {() => <AppShell />}
    </If>
  );
}

function RootApp() {
  const ready = signal(false);
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <BridgeHost onReady={() => ready.set(true)} />
        <ShellGate ready={() => ready()} />
      </View>
    </Window>
  );
}

export function App() {
  return <RootApp />;
}
