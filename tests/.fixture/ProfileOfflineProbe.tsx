//! Offline image probe: small profile fixture with an unreachable image origin
//! so placeholders stay visible and structured failure reasons are observable.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, ProfileHost } from "genshin-go/native";
import { ProfilePage } from "../../ui/profile/ProfilePage";
import { loadProfileIcon, type ProfileIconResult } from "../../ui/profile/bridge";

FixtureMetrics.useOfflineProfileFixture();

function summarize(result: ProfileIconResult): string {
  return result.reason ? `${result.status}:${result.reason}` : result.status;
}

function Probe() {
  const ready = signal(false);
  const offline = signal("");

  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <ProfileHost
          onReady={() => {
            ready.set(true);
            loadProfileIcon({
              kind: "character",
              key: "Traveler",
              configId: "10000005",
              rarity: 5,
            }).then((result) => offline.set(summarize(result)));
          }}
        />
        <View testID="probe-offline-result" style={{ flexShrink: 0 }}>
          <Text>{offline()}</Text>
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
