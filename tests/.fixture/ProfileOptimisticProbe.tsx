//! Optimistic roster selection probe with controllable delayed/failing bridge.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { ProfileHost } from "genshin-go/native";
import { ProfilePage } from "../../ui/profile/ProfilePage";
import { selectProfileCharacter } from "../../ui/profile/bridge";
import type { ProfileSnapshot } from "../../ui/profile/types";

function Probe() {
  const ready = signal(false);
  const failNext = signal(false);
  const delayMs = 450;

  const requestCharacter = (identity: string): Promise<ProfileSnapshot> => {
    const shouldFail = failNext();
    if (shouldFail) failNext.set(false);
    return new Promise((resolve, reject) => {
      setTimeout(() => {
        if (shouldFail) {
          reject(new Error("simulated select failure"));
          return;
        }
        selectProfileCharacter(identity).then(resolve, reject);
      }, delayMs);
    });
  };

  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <ProfileHost
          onReady={() => {
            ready.set(true);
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
          <View testID="probe-fail-next" onPress={() => failNext.set(true)}>
            <Text>下次失败</Text>
          </View>
        </View>
        <If when={ready()}>
          {() => (
            <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
              <ProfilePage
                collapsed={false}
                active={() => true}
                onNavigate={() => {}}
                selectCharacter={requestCharacter}
              />
            </View>
          )}
        </If>
      </View>
    </Window>
  );
}

mount(() => <Probe />);
