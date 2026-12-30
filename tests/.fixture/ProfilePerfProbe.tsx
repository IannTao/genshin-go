//! Real profile page probe for hidden-page guards and detail icon cache reuse.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, ProfileHost } from "genshin-go/native";
import { ProfilePage } from "../../ui/profile/ProfilePage";
import { nativeIconFetcher, setIconFetcher } from "../../ui/iconLoader";

let iconRequests = 0;
setIconFetcher((ref) => {
  iconRequests += 1;
  return nativeIconFetcher(ref);
});

function Probe() {
  const ready = signal(false);
  const iconCounter = signal(0);
  const plans = signal(0);
  const dashboard = signal(0);
  const refresh = () => {
    iconCounter.set(iconRequests);
    plans.set(FixtureMetrics.profileGrowthPlansRequests());
    dashboard.set(FixtureMetrics.profileGrowthDashboardRequests());
  };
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
              iconRequests = 0;
              FixtureMetrics.resetProfileMetrics();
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
            <Text>{`icon=${iconCounter()}`}</Text>
          </View>
          <View testID="probe-counter-plans">
            <Text>{`plans=${plans()}`}</Text>
          </View>
          <View testID="probe-counter-dashboard">
            <Text>{`dashboard=${dashboard()}`}</Text>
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
