//! Real profile page probe for hidden-page guards and detail icon cache reuse.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { ProfileHost } from "genshin-go/native";
import { ProfilePage } from "../../ui/profile/ProfilePage";
import {
  profileBridgeCounters,
  resetProfileBridgeCounters,
} from "../../ui/profile/bridge";

function Probe() {
  const ready = signal(false);
  const counters = signal(profileBridgeCounters());
  const refresh = () => counters.set(profileBridgeCounters());
  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <ProfileHost
          onReady={() => {
            ready.set(true);
            refresh();
          }}
        />
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            gap: 4,
            flexShrink: 0,
          }}
        >
          <View
            testID="probe-reset"
            onPress={() => {
              resetProfileBridgeCounters();
              refresh();
            }}
          >
            <Text>重置</Text>
          </View>
          <View testID="probe-refresh" onPress={refresh}>
            <Text>读取</Text>
          </View>
        </View>
        <View style={{ flexDirection: "row", gap: 12, flexShrink: 0 }}>
          <View testID="probe-counter-icon">
            <Text>{`icon=${counters().icon}`}</Text>
          </View>
          <View testID="probe-counter-plans">
            <Text>{`plans=${counters().growthPlans}`}</Text>
          </View>
          <View testID="probe-counter-dashboard">
            <Text>{`dashboard=${counters().growthDashboard}`}</Text>
          </View>
        </View>
        <If when={ready()}>
          {() => (
            <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
              <ProfilePage
                collapsed={false}
                active={() => true}
                onNavigate={() => {}}
              />
            </View>
          )}
        </If>
      </View>
    </Window>
  );
}

mount(() => <Probe />);
