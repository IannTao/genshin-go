// TSX fixture root: host controls mount first; AppShell remounts when the runtime reopens.
import { View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureHost } from "genshin-go/native";
import { AppShell } from "../../ui/shell/AppShell";

function SessionGate(props: { generation: () => number }) {
  return (
    <Each
      of={props.generation() > 0 ? [props.generation()] : []}
      key={(value) => value}
    >
      {() => <AppShell />}
    </Each>
  );
}

function AccountFixtureApp() {
  const generation = signal(0);
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <FixtureHost
          onReady={({ generation: next }) => generation.set(next)}
        />
        <SessionGate generation={() => generation()} />
      </View>
    </Window>
  );
}

mount(() => <AccountFixtureApp />);
