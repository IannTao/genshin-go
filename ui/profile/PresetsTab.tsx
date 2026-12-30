//! Artifact presets, multi-character optimizer and frost/dust planning tab.

import { View, effect, signal, untracked } from "nsh";
import { SegmentedControl } from "../design/components";
import { SPACE_2, SPACE_3 } from "../design/spacing";
import type { PageKey } from "../shell/navigation";
import { PlannerPanel } from "./PlannerPanel";
import {
  PresetWearBoard,
  PresetWearHeader,
} from "./PresetBoard";
import { NativeProfile } from "genshin-go/native";
import type { ProfileSnapshot } from "genshin-go/native";

type PresetSection = "wear" | "optimize" | "resource";

const SECTION_OPTIONS = [
  { value: "wear", label: "预设与穿戴" },
  { value: "optimize", label: "多角色配装优化" },
  { value: "resource", label: "霜尘规划" },
] as const;

export interface PresetsTabProps {
  snapshot: () => ProfileSnapshot;
  apply: (next: ProfileSnapshot) => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
  active: () => boolean;
  focusIdentity: () => string | null;
  onFocusConsumed: () => void;
}

export function PresetsTab(props: PresetsTabProps) {
  const snapshot = () => props.snapshot();
  const section = signal<PresetSection>("wear");
  const filter = signal<string>("all");
  const selectedId = signal<number | null>(null);
  const selectNew = signal(false);
  const roster = () => snapshot().roster;

  effect(() => {
    if (!props.active()) return;
    const identity = props.focusIdentity();
    if (!identity) return;
    const current = snapshot().detail;
    untracked(() => {
      section.set("wear");
      filter.set("all");
      if (current?.identity !== identity) {
        props.run(NativeProfile.selectCharacter(identity));
      }
      props.onFocusConsumed();
    });
  });

  effect(() => {
    if (!props.active()) return;
    if (section() !== "wear") return;
    if (!snapshot().activeUid) return;
    if (snapshot().detail) return;
    if (roster().state !== "list") return;
    const first = roster().cards[0];
    if (first) {
      untracked(() => {
        props.run(NativeProfile.selectCharacter(first.identity));
      });
    }
  });

  effect(() => {
    if (!props.active()) return;
    const current = filter();
    if (current === "all") return;
    const detail = snapshot().detail;
    if (!detail) return;
    const exists =
      detail.identity === current ||
      detail.presets.cards.some(
        (card) => card.characterIdentity === current,
      );
    if (!exists) {
      untracked(() => filter.set("all"));
    }
  });

  const createPreset = () => {
    const current = snapshot().detail;
    if (!current) return;
    const activeFilter = filter();
    let identity: string | undefined;
    if (activeFilter !== "all") {
      identity = activeFilter;
    } else {
      const selected = current.presets.cards.find(
        (card) => card.id === selectedId(),
      );
      identity =
        selected?.characterIdentity ??
        current.presets.cards[0]?.characterIdentity ??
        current.identity;
    }
    selectNew.set(true);
    props.run(NativeProfile.presetCreate(identity ? { identity: identity } : {}));
  };

  return (
    <View
      testID="profile-planner-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <SegmentedControl
          label="圣遗物预设与配装视图"
          testID="planner-section"
          value={section()}
          options={SECTION_OPTIONS}
          onChange={(value) => section.set(value as PresetSection)}
        />
        <If when={props.active() && section() === "wear"}>
          <PresetWearHeader
            snapshot={props.snapshot}
            filter={filter}
            selectedId={selectedId}
            onCreate={createPreset}
          />
        </If>
      </View>
      <If when={props.active() && section() === "wear"}>
        <View
          testID="preset-wear-section"
          style={{ width: "100%", minWidth: 0, display: "flex" }}
        >
          <PresetWearBoard
            snapshot={props.snapshot}
            filter={filter}
            selectedId={selectedId}
            selectNew={selectNew}
            onCreate={createPreset}
            run={props.run}
            onNavigate={props.onNavigate}
          />
        </View>
      </If>
      <If when={section() !== "wear"}>
        <PlannerPanel
          snapshot={props.snapshot}
          apply={props.apply}
          run={props.run}
          active={props.active}
          onNavigate={props.onNavigate}
          section={() => (section() === "resource" ? "resource" : "optimize")}
          onSectionChange={(next) => section.set(next)}
        />
      </If>
    </View>
  );
}
