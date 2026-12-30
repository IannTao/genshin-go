//! 90-character large-account probe: exposes profile bridge, SQLite decode,
//! projection and loopback image counters while rendering the real profile page.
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

FixtureMetrics.useLargeProfileFixture();

function Probe() {
  const ready = signal(false);
  const icon = signal(0);
  const plans = signal(0);
  const dashboard = signal(0);
  const selectCalls = signal(0);
  const connections = signal(0);
  const decodes = signal(0);
  const rows = signal(0);
  const snapshots = signal(0);
  const planner = signal(0);
  const rosterCards = signal(0);
  const details = signal(0);
  const selectMs = signal(0);
  const served = signal(0);
  const imgNotFound = signal(0);
  const fixtureInfo = signal("");
  const screenshotDir = FixtureMetrics.profileScreenshotDir();

  const refresh = () => {
    fixtureInfo.set(FixtureMetrics.profileFixtureInfo());
    icon.set(iconRequests);
    plans.set(FixtureMetrics.profileGrowthPlansRequests());
    dashboard.set(FixtureMetrics.profileGrowthDashboardRequests());
    selectCalls.set(FixtureMetrics.profileSelectRequests());
    connections.set(FixtureMetrics.profileStoreConnections());
    decodes.set(FixtureMetrics.profileStoreJsonDecodes());
    rows.set(FixtureMetrics.profileStoreRows());
    snapshots.set(FixtureMetrics.profileSnapshotCount());
    planner.set(FixtureMetrics.profilePlannerRecomputeCount());
    rosterCards.set(FixtureMetrics.profileRosterCardCount());
    details.set(FixtureMetrics.profileDetailProjectionCount());
    selectMs.set(FixtureMetrics.profileLastSelectMs());
    served.set(FixtureMetrics.profileImageServedCount());
    imgNotFound.set(FixtureMetrics.profileImageNotFoundCount());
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
            padding: 4,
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
            <Text>reset</Text>
          </View>
          <View testID="probe-refresh" onPress={refresh}>
            <Text>refresh</Text>
          </View>
        </View>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, flexShrink: 0 }}>
          <View testID="probe-counter-icon">
            <Text>{`icon=${icon()}`}</Text>
          </View>
          <View testID="probe-counter-plans">
            <Text>{`plans=${plans()}`}</Text>
          </View>
          <View testID="probe-counter-dashboard">
            <Text>{`dashboard=${dashboard()}`}</Text>
          </View>
          <View testID="probe-counter-select">
            <Text>{`selectCalls=${selectCalls()}`}</Text>
          </View>
          <View testID="probe-counter-connections">
            <Text>{`connections=${connections()}`}</Text>
          </View>
          <View testID="probe-counter-decodes">
            <Text>{`decodes=${decodes()}`}</Text>
          </View>
          <View testID="probe-counter-rows">
            <Text>{`rows=${rows()}`}</Text>
          </View>
          <View testID="probe-counter-snapshots">
            <Text>{`snapshots=${snapshots()}`}</Text>
          </View>
          <View testID="probe-counter-planner">
            <Text>{`planner=${planner()}`}</Text>
          </View>
          <View testID="probe-counter-roster-cards">
            <Text>{`rosterCards=${rosterCards()}`}</Text>
          </View>
          <View testID="probe-counter-details">
            <Text>{`details=${details()}`}</Text>
          </View>
          <View testID="probe-counter-select-ms">
            <Text>{`selectMs=${selectMs()}`}</Text>
          </View>
          <View testID="probe-counter-served">
            <Text>{`served=${served()}`}</Text>
          </View>
          <View testID="probe-counter-img-not-found">
            <Text>{`imgNotFound=${imgNotFound()}`}</Text>
          </View>
        </View>
        <View testID="probe-fixture-info">
          <Text>{`fixtureInfo=${fixtureInfo()}`}</Text>
        </View>
        <View testID="probe-screenshot-dir">
          <Text>{`screenshotDir=${screenshotDir}`}</Text>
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
