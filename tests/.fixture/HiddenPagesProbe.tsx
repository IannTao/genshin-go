//! Hidden-page bridge probe: mounts the inventory and achievement pages behind
//! `display: none` so tests can verify inactive pages skip their browse reads.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FixtureMetrics, ProfileHost } from "genshin-go/native";
import { AchievementsPage } from "../../ui/achievements/AchievementsPage";
import { InventoryPage } from "../../ui/inventory/InventoryPage";

function Probe() {
  const ready = signal(false);
  const page = signal<"hidden" | "inventory" | "achievements">("hidden");
  const uid = signal<string | null>("123450991");
  const inventoryCount = signal(0);
  const achievementsCount = signal(0);
  const refresh = () => {
    inventoryCount.set(FixtureMetrics.inventoryBrowseCount());
    achievementsCount.set(FixtureMetrics.achievementsBrowseCount());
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
        <If when={ready()}>
          {() => (
            <View style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
              <View style={{ flexDirection: "row" }}>
                <View
                  testID="probe-reset"
                  onPress={() => {
                    FixtureMetrics.resetInventoryBrowseCount();
                    FixtureMetrics.resetAchievementsBrowseCount();
                    refresh();
                  }}
                >
                  <Text>重置</Text>
                </View>
                <View
                  testID="probe-change-uid"
                  onPress={() => uid.set("123450992")}
                >
                  <Text>切换</Text>
                </View>
                <View
                  testID="probe-show-inventory"
                  onPress={() => page.set("inventory")}
                >
                  <Text>背包</Text>
                </View>
                <View
                  testID="probe-show-achievements"
                  onPress={() => page.set("achievements")}
                >
                  <Text>成就</Text>
                </View>
                <View testID="probe-hide" onPress={() => page.set("hidden")}>
                  <Text>隐藏</Text>
                </View>
                <View testID="probe-refresh" onPress={refresh}>
                  <Text>读取</Text>
                </View>
              </View>
              <View
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "inventory" ? "flex" : "none",
                }}
              >
                <InventoryPage
                  active={() => page() === "inventory"}
                  uid={() => uid()}
                  onOpenAccount={() => {}}
                />
              </View>
              <View
                style={{
                  flex: 1,
                  minHeight: 0,
                  minWidth: 0,
                  display: page() === "achievements" ? "flex" : "none",
                }}
              >
                <AchievementsPage
                  active={() => page() === "achievements"}
                  uid={() => uid()}
                  onOpenAccount={() => {}}
                />
              </View>
              <View testID="probe-inventory-count">
                <Text>{String(inventoryCount())}</Text>
              </View>
              <View testID="probe-achievements-count">
                <Text>{String(achievementsCount())}</Text>
              </View>
            </View>
          )}
        </If>
      </View>
    </Window>
  );
}

mount(() => <Probe />);
