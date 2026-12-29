// Capture-only fixture entry: mounts the isolated FixtureHost so state matrix
// screenshots can drive the same fixture controls as interactive tests, then
// collapses the fixture panel before taking the app screenshot.
import { Text, View, mount, signal } from "nsh";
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

export function CaptureFixtureApp() {
  const generation = signal(0);
  const showControls = signal(true);
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0, flexDirection: "column" }}>
        <View
          style={{
            flexShrink: 0,
            height: showControls() ? undefined : 0,
            overflow: "hidden",
          }}
        >
          <View
            testID="capture-fixture-hide"
            role="button"
            onPress={() => showControls.set(false)}
            style={{ height: 28, alignItems: "center", paddingHorizontal: 12 }}
          >
            <Text style={{ fontSize: 12 }}>隐藏夹具控制</Text>
          </View>
          <FixtureHost
            onReady={({ generation: next }) => generation.set(next)}
          />
        </View>
        <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
          <SessionGate generation={() => generation()} />
        </View>
      </View>
    </Window>
  );
}

mount(() => <CaptureFixtureApp />);
