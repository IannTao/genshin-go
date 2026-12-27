//! Artifact presets, multi-character optimizer and frost/dust planning tab.

import { Text, View, effect, signal, untracked } from "nsh";
import {
  Button,
  Card,
  EmptyState,
  SegmentedControl,
  StatusDot,
} from "../design/components";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { selectProfileCharacter } from "./bridge";
import { PlannerPanel } from "./PlannerPanel";
import {
  ProfileAvatar,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import { PresetsSection } from "./RosterPanel";
import type { ProfileSnapshot, RosterCard } from "./types";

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
  const roster = () => snapshot().roster;

  effect(() => {
    if (!props.active()) return;
    const identity = props.focusIdentity();
    if (!identity) return;
    const current = snapshot().detail;
    untracked(() => {
      section.set("wear");
      if (current?.identity !== identity) {
        props.run(selectProfileCharacter(identity));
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
        props.run(selectProfileCharacter(first.identity));
      });
    }
  });

  return (
    <View
      testID="profile-planner-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <SegmentedControl
        label="圣遗物预设与配装视图"
        testID="planner-section"
        value={section()}
        options={SECTION_OPTIONS}
        onChange={(value) => section.set(value as PresetSection)}
      />
      <If when={props.active() && section() === "wear"}>
        <View
          testID="preset-wear-section"
          style={{ width: "100%", minWidth: 0, display: "flex" }}
        >
          <PresetWearView
            snapshot={props.snapshot}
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

function PresetWearView(props: {
  snapshot: () => ProfileSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const snapshot = () => props.snapshot();
  const detail = () => snapshot().detail;
  const cards = () => snapshot().roster.cards;
  const rosterState = () => snapshot().roster.state;

  return (
    <View
      testID="preset-wear-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <ProfileSectionCard
        testID="preset-characters-card"
        title="选择角色"
        gap={SPACE_2}
      >
        <If
          when={cards().length > 0}
          else={
            <If when={rosterState() === "empty" || rosterState() === "noUid"}>
              <EmptyState
                testID="preset-no-roster-empty"
                title="已拥有角色尚未同步"
                action={
                  <Button
                    testID="preset-no-roster-cta"
                    label="前往首页"
                    variant="primary"
                    onPress={() => props.onNavigate("home")}
                  />
                }
              />
            </If>
          }
        >
          <View
            testID="preset-character-strip"
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Each of={cards()} key={(card) => card.identity}>
              {(card) => (
                <PresetCharacterButton
                  card={card}
                  selected={detail()?.identity === card().identity}
                  onPress={() =>
                    props.run(selectProfileCharacter(card().identity))
                  }
                />
              )}
            </Each>
          </View>
        </If>
      </ProfileSectionCard>
      <If when={detail()}>
        {(current) => (
          <View
            testID="preset-selected-wear"
            style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
          >
            <View
              testID="preset-selected-character"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "center",
                gap: SPACE_3,
              }}
            >
              <ProfileAvatar
                icon={() => current().gachaIcon ?? current().icon}
                size={40}
                testID="preset-selected-character-avatar"
                accessibilityLabel={current().name}
              />
              <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                <Text
                  style={{
                    fontSize: CONTROL,
                    fontWeight: "600",
                    color: p().ink,
                  }}
                >
                  {current().name}
                </Text>
                <Text
                  style={{
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {current().levelLine}
                </Text>
              </View>
            </View>
            <PresetsSection
              presets={() => current().presets}
              run={props.run}
              onNavigate={props.onNavigate}
            />
          </View>
        )}
      </If>
    </View>
  );
}

function PresetCharacterButton(props: {
  card: () => RosterCard;
  selected: boolean;
  onPress: () => void;
}) {
  const card = () => props.card();
  return (
    <Card
      testID={`preset-character-${card().key}-${card().elementKey}`}
      accessibilityLabel={card().name}
      selected={props.selected}
      onPress={props.onPress}
      style={{
        padding: SPACE_2,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        borderColor: props.selected ? p().accent : p().border,
        backgroundColor: props.selected ? p().navActiveBg : p().card,
      }}
    >
      <ProfileAvatar
        icon={() => card().gachaIcon ?? card().icon}
        size={32}
        testID={`preset-character-avatar-${card().key}-${card().elementKey}`}
        accessibilityLabel={iconLabel(card().name, card().icon)}
      />
      <Text
        style={{
          fontSize: BODY,
          fontWeight: "500",
          color: props.selected ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {card().name}
      </Text>
      <If when={props.selected}>
        <StatusDot tone="accent" size={6} />
      </If>
    </Card>
  );
}
