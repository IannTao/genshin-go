//! Large-account fixture root for inventory pagination and snapshot-history
//! selection contracts: seeds the four-snapshot 90-character inventory.
import { View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, ProfileHost } from "genshin-go/native";
import { AppShell } from "../../ui/shell/AppShell";

FixtureMetrics.useLargeProfileFixture();

function ShellGate(props: { ready: () => boolean }) {
  return (
    <If when={props.ready()}>
      {() => <AppShell />}
    </If>
  );
}

function InventoryLargeFixtureApp() {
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

mount(() => <InventoryLargeFixtureApp />);
