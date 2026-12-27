//! Icon cache, lazy roster rendering and hidden preset strip probe.
import { Text, View, mount, Scroll, signal } from "nsh";
import { Window } from "nsh/desktop";
import { ProfileHost } from "genshin-go/native";
import { ProfileIcon } from "../../ui/profile/parts";
import { PresetsTab } from "../../ui/profile/PresetsTab";
import { RosterPanel } from "../../ui/profile/RosterPanel";
import {
  profileBridgeCounters,
  resetProfileBridgeCounters,
} from "../../ui/profile/bridge";
import {
  emptyProfileSnapshot,
  type IconRef,
  type ProfileSnapshot,
  type RosterCard,
} from "../../ui/profile/types";

const AMBER_ICON: IconRef = {
  kind: "gacha",
  key: "Amber",
  configId: "10000021",
  rarity: 4,
};
const TRAVELER_ICON: IconRef = {
  kind: "gacha",
  key: "Traveler",
  configId: "10000005",
  rarity: 5,
};

function syntheticCard(index: number): RosterCard {
  const key = `Hidden${index}`;
  return {
    identity: `synthetic-${index}`,
    key,
    elementKey: "Pyro",
    elementLabel: "火",
    testIdOpen: `synthetic-open-${index}`,
    testIdIcon: `synthetic-icon-${index}`,
    name: `测试角色${index}`,
    elementBadge: "火",
    level: 80,
    ascension: 5,
    constellation: 2,
    constellationLabel: "2命",
    rarity: 5,
    weaponTypeKey: "sword",
    weaponTypeLabel: "单手剑",
    levelLine: "Lv.80",
    talentLine: "天赋 6/7/8",
    talents: [6, 7, 8],
    growthKey: `growth-${index}`,
    weapon: {
      key: `Weapon${index}`,
      name: `武器${index}`,
      level: 80,
      refinement: 1,
      ascension: 5,
      rarity: 4,
      icon: { kind: "weapon", key: `SyntheticWeapon${index}`, rarity: 4 },
    },
    artifactSet: {
      setKey: `Set${index}`,
      name: `套装${index}`,
      slot: "flower",
      rarity: 5,
      icon: {
        kind: "artifact",
        setKey: `SyntheticSet${index}`,
        slot: "flower",
        rarity: 5,
      },
    },
    icon: {
      kind: "character",
      key: `SyntheticCharacter${index}`,
      configId: null,
      rarity: 5,
    },
    gachaIcon: {
      kind: "gacha",
      key: `SyntheticGacha${index}`,
      configId: null,
      rarity: 5,
    },
  };
}

function syntheticSnapshot(count: number): ProfileSnapshot {
  const snapshot = emptyProfileSnapshot();
  return {
    ...snapshot,
    activeUid: "123450991",
    roster: {
      state: "list",
      cards: Array.from({ length: count }, (_, index) => syntheticCard(index)),
    },
  };
}

function Probe() {
  const ready = signal(false);
  const duplicatesVisible = signal(false);
  const alternateIcon = signal(false);
  const hiddenPresetsVisible = signal(false);
  const syntheticRosterVisible = signal(false);
  const counters = signal(profileBridgeCounters());
  const syntheticSnapshotValue = signal(syntheticSnapshot(90));

  const refresh = () => counters.set(profileBridgeCounters());
  const activeIcon = () => (alternateIcon() ? TRAVELER_ICON : AMBER_ICON);

  return (
    <Window id="main">
      <View style={{ flex: 1, minHeight: 0, minWidth: 0, gap: 4, padding: 8 }}>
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
          <View
            testID="probe-duplicates-toggle"
            onPress={() => duplicatesVisible.set(!duplicatesVisible())}
          >
            <Text>重复图标</Text>
          </View>
          <View
            testID="probe-switch-icon"
            onPress={() => alternateIcon.set(!alternateIcon())}
          >
            <Text>切换图标</Text>
          </View>
          <View
            testID="probe-hidden-presets-toggle"
            onPress={() => hiddenPresetsVisible.set(!hiddenPresetsVisible())}
          >
            <Text>隐藏预设</Text>
          </View>
          <View
            testID="probe-synthetic-roster-toggle"
            onPress={() => syntheticRosterVisible.set(!syntheticRosterVisible())}
          >
            <Text>九十角色</Text>
          </View>
        </View>
        <View
          style={{
            flexDirection: "row",
            gap: 12,
            flexShrink: 0,
          }}
        >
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
            <View style={{ flex: 1, minHeight: 0, minWidth: 0, gap: 4 }}>
              <View testID="probe-ready">
                <Text>就绪</Text>
              </View>
              <If when={duplicatesVisible()}>
                <View
                  testID="probe-duplicate-grid"
                  style={{
                    flexDirection: "row",
                    flexWrap: "wrap",
                    gap: 4,
                    flexShrink: 0,
                  }}
                >
                  <Each of={Array.from({ length: 90 }, (_, index) => index)} key="index">
                    {(index) => (
                      <ProfileIcon
                        icon={activeIcon}
                        testId={`dup-icon-${index()}`}
                        size={24}
                      />
                    )}
                  </Each>
                </View>
              </If>
              <If when={hiddenPresetsVisible()}>
                <PresetsTab
                  snapshot={() => syntheticSnapshotValue()}
                  apply={() => {}}
                  run={() => {}}
                  active={() => false}
                  onNavigate={() => {}}
                  focusIdentity={() => null}
                  onFocusConsumed={() => {}}
                />
              </If>
              <If when={syntheticRosterVisible()}>
                <View
                  testID="probe-synthetic-host"
                  style={{ width: 720, height: 620, minHeight: 0 }}
                >
                  <Scroll
                    testID="probe-synthetic-scroll"
                    style={{ flex: 1, minHeight: 0, minWidth: 0 }}
                  >
                    <RosterPanel
                      snapshot={() => syntheticSnapshotValue()}
                      apply={() => {}}
                      run={() => {}}
                      active={() => true}
                      onSelect={() => {}}
                      onNavigate={() => {}}
                      onOpenGrowth={() => {}}
                      onOpenPresets={() => {}}
                    />
                  </Scroll>
                </View>
              </If>
            </View>
          )}
        </If>
      </View>
    </Window>
  );
}

mount(() => <Probe />);
