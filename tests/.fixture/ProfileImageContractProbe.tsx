//! Real-image contract probe: contract seed with Nahida overrides and equip
//! fallbacks, driven against the fixture loopback image server.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, ProfileHost } from "genshin-go/native";
import { ProfilePage } from "../../ui/profile/ProfilePage";
import { loadProfileIcon, type ProfileIconResult } from "../../ui/profile/bridge";

FixtureMetrics.useContractProfileFixture();

function summarize(result: ProfileIconResult): string {
  return result.reason ? `${result.status}:${result.reason}` : result.status;
}

function Probe() {
  const ready = signal(false);
  const log = signal("");
  const served = signal(0);
  const notFound = signal(0);
  const itemOverride = signal("");
  const itemEquip = signal("");
  const missingKey = signal("");
  const notFoundResult = signal("");

  const refresh = () => {
    log.set(FixtureMetrics.profileImageRequestLog());
    served.set(FixtureMetrics.profileImageServedCount());
    notFound.set(FixtureMetrics.profileImageNotFoundCount());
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
          <View testID="probe-refresh" onPress={refresh}>
            <Text>refresh</Text>
          </View>
          <View
            testID="probe-request-item-override"
            onPress={() => {
              loadProfileIcon({ kind: "item", key: "EelMeat", rarity: 1 }).then(
                (result) => itemOverride.set(summarize(result)),
              );
            }}
          >
            <Text>item override</Text>
          </View>
          <View
            testID="probe-request-item-equip"
            onPress={() => {
              loadProfileIcon({ kind: "item", key: "Mora", rarity: 1 }).then(
                (result) => itemEquip.set(summarize(result)),
              );
            }}
          >
            <Text>item equip</Text>
          </View>
          <View
            testID="probe-request-missing"
            onPress={() => {
              loadProfileIcon({
                kind: "character",
                key: "NotARealCharacter",
                rarity: 5,
              }).then((result) => missingKey.set(summarize(result)));
            }}
          >
            <Text>missing key</Text>
          </View>
          <View
            testID="probe-fail-images-toggle"
            onPress={() => {
              FixtureMetrics.setProfileImageFailure(true);
            }}
          >
            <Text>fail images</Text>
          </View>
          <View
            testID="probe-restore-images"
            onPress={() => {
              FixtureMetrics.setProfileImageFailure(false);
            }}
          >
            <Text>restore images</Text>
          </View>
          <View
            testID="probe-request-404"
            onPress={() => {
              loadProfileIcon({
                kind: "weapon",
                key: "MistsplitterReforged",
                rarity: 5,
              }).then((result) => notFoundResult.set(summarize(result)));
            }}
          >
            <Text>request 404</Text>
          </View>
        </View>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, flexShrink: 0 }}>
          <View testID="probe-image-served">
            <Text>{`served=${served()}`}</Text>
          </View>
          <View testID="probe-image-not-found">
            <Text>{`notFound=${notFound()}`}</Text>
          </View>
          <View testID="probe-item-override">
            <Text>{itemOverride()}</Text>
          </View>
          <View testID="probe-item-equip">
            <Text>{itemEquip()}</Text>
          </View>
          <View testID="probe-missing-key">
            <Text>{missingKey()}</Text>
          </View>
          <View testID="probe-request-404-result">
            <Text>{notFoundResult()}</Text>
          </View>
        </View>
        <View testID="probe-image-log" style={{ maxHeight: 48, overflow: "hidden" }}>
          <Text>{`imglog=${log()}`}</Text>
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
