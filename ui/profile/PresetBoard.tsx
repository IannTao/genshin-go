//! Artifact preset list + slot checklist + split editor for the wear view.

import type { Signal, ViewRef } from "nsh";
import { Text, View, effect, reduceMotion, signal, untracked, windowSize } from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  Button,
  Card,
  CompactField,
  ConfirmDialog,
  DataTable,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  Icon,
  NoticeBanner,
  PillBadge,
  QuietLink,
  SubtleCell,
  TextInput,
  ToggleSwitch,
  focusRing,
} from "../design/components";
import type { DataTableColumn } from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_RIGHT,
  ICON_PLUS,
  ICON_PLAY,
  ICON_TRASH,
} from "../design/icons";
import {
  MICRO,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, DETAIL_TITLE, EYEBROW, META } from "../design/typography";
import type { PageKey } from "../shell/navigation";
import { pushNotification } from "../shell/notifications";
import {
  presetAutoConfig,
  presetAutoToggle,
  presetCloseEditor,
  presetDeleteCancel,
  presetDeleteConfirm,
  presetDeleteRequest,
  presetEdit,
  presetPickerClose,
  presetPickerFilter,
  presetPickerSelect,
  presetPickerSort,
  presetSave,
  presetSceneAdd,
  presetSceneAddCurrent,
  presetSceneRemove,
  presetSetName,
  presetSlotClear,
  presetSlotCurrent,
  presetSlotWarehouse,
  presetTeamClear,
  presetTeamToggle,
  presetWearCancel,
  presetWearConfirm,
  presetWearOpen,
  presetWearPreview,
  presetWearTarget,
} from "./bridge";
import {
  Labeled,
  ProfileAvatar,
  ProfileIcon,
  ProfileNestedCard,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import type {
  AutomationPanel,
  CharacterDetail,
  EditorSlot,
  IconRef,
  PickerArtifact,
  PresetCard,
  PresetEditor,
  PresetPicker,
  PresetSlotRow,
  PresetWearPreview,
  PresetsSnapshot,
  ProfileSnapshot,
  RosterSnapshot,
} from "./types";

export interface PresetWearHeaderProps {
  snapshot: () => ProfileSnapshot;
  filter: Signal<string>;
  selectedId: Signal<number | null>;
  onCreate: () => void;
}

function characterChips(snapshot: () => ProfileSnapshot) {
  const detail = snapshot().detail;
  if (!detail) return [];
  const seen = new Set<string>();
  const chips: Array<{
    identity: string;
    name: string;
    key: string;
    elementKey: string;
  }> = [];
  for (const card of detail.presets.cards) {
    if (seen.has(card.characterIdentity)) continue;
    seen.add(card.characterIdentity);
    chips.push({
      identity: card.characterIdentity,
      name: card.characterName,
      key: card.characterKey,
      elementKey: card.characterElementKey,
    });
  }
  if (!seen.has(detail.identity)) {
    chips.push({
      identity: detail.identity,
      name: detail.name,
      key: detail.identity,
      elementKey: detail.elementKey,
    });
  }
  return chips;
}

/** Top-right character filter chips and new-preset trigger for the wear view. */
export function PresetWearHeader(props: PresetWearHeaderProps) {
  const snapshot = () => props.snapshot();
  const detail = () => snapshot().detail;
  const chips = () => characterChips(snapshot);
  return (
    <If when={detail()}>
      {(current) => {
        const snapshotPresets = (): PresetsSnapshot => current().presets;
        return (
          <View
            testID="preset-characters-card"
            style={{
              flex: 1,
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              justifyContent: "flex-end",
              gap: SPACE_2,
            }}
          >
            <View
              testID="preset-character-strip"
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
                minWidth: 0,
              }}
            >
              <FilterChip
                testID="preset-character-filter-all"
                label="全部角色"
                selected={props.filter() === "all"}
                onPress={() => props.filter.set("all")}
              />
              <Each of={chips()} key={(chip) => chip.identity}>
                {(chip) => (
                  <FilterChip
                    testID={`preset-character-filter-${chip().identity}`}
                    label={chip().name}
                    accessibilityLabel={`筛选角色：${chip().name}`}
                    selected={props.filter() === chip().identity}
                    onPress={() => props.filter.set(chip().identity)}
                  />
                )}
              </Each>
            </View>
            <If
              when={snapshotPresets().writable}
              else={
                <>
                  <View testID="profile-character-detail-preset-create-disabled">
                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                      {snapshotPresets().disabledLabel}
                    </Text>
                  </View>
                  <View testID="profile-character-detail-preset-create-readonly">
                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                      {snapshotPresets().readonlyText ?? ""}
                    </Text>
                  </View>
                </>
              }
            >
              <If when={!snapshotPresets().editor}>
                <Button
                  testID="profile-character-detail-preset-create"
                  label={snapshotPresets().createLabel}
                  icon={ICON_PLUS}
                  variant="outline"
                  onPress={props.onCreate}
                />
              </If>
            </If>
          </View>
        );
      }}
    </If>
  );
}

function stackedLayout(): boolean {
  return windowSize().width < 1280;
}

function slotBadge(card: PresetCard): { label: string; tone: "warning" | "info" | "neutral" | "positive" | "pending" } {
  const rows = card.slotRows;
  if (rows.some((row) => row.statusKey === "missing" || row.statusKey === "mismatch")) {
    return { label: "异常", tone: "warning" };
  }
  if (rows.some((row) => row.statusKey === "borrow")) {
    return { label: "拆装", tone: "info" };
  }
  if (rows.some((row) => row.statusKey === "pending")) {
    return { label: "待核验", tone: "pending" };
  }
  if (rows.every((row) => row.statusKey === "empty")) {
    return { label: "空位", tone: "neutral" };
  }
  return { label: "就绪", tone: "positive" };
}

function SlotArtIcon(props: {
  icon: IconRef | null;
  slotKey: string;
  testId: string;
  size: number;
  levelLabel?: string | null;
  levelTestId?: string;
  accessibilityLabel: string;
}) {
  const fallback = (): IconRef =>
    props.icon ?? {
      kind: "artifact",
      setKey: "",
      slot: props.slotKey,
      rarity: 3,
    };
  return (
    <View
      style={{
        width: props.size,
        height: props.size,
        flexShrink: 0,
        position: "relative",
      }}
    >
      <ProfileIcon
        icon={fallback}
        testId={props.testId}
        size={props.size}
        artifact
        accessibilityLabel={props.accessibilityLabel}
      />
      <If when={props.levelLabel}>
        {(label) => (
          <View
            testID={props.levelTestId}
            style={{
              position: "absolute",
              right: 0,
              bottom: 0,
              paddingHorizontal: MICRO,
              borderRadius: MICRO,
              backgroundColor: p().primaryBg,
            }}
          >
            <Text
              style={{
                fontSize: EYEBROW,
                fontWeight: "600",
                color: p().primaryInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {label()}
            </Text>
          </View>
        )}
      </If>
    </View>
  );
}

function PresetListItem(props: {
  card: () => PresetCard;
  selected: boolean;
  onSelect: () => void;
}) {
  const card = () => props.card();
  const badge = () => slotBadge(card());
  return (
    <Card
      testID={`profile-preset-list-item-${card().id}`}
      accessibilityLabel={`${card().name} · ${card().characterName}`}
      selected={props.selected}
      onPress={props.onSelect}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_2,
      }}
    >
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <ProfileAvatar
          icon={() => card().characterIcon}
          size={36}
          testID={`profile-preset-list-avatar-${card().id}`}
          accessibilityLabel={iconLabel(card().characterName, card().characterIcon)}
        />
        <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
          <View testID={`profile-preset-list-item-${card().id}-name`} style={{ minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                fontWeight: "600",
                color: props.selected ? p().navActiveInk : p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {card().name}
            </Text>
          </View>
          <Text
            style={{
              fontSize: META,
              color: props.selected ? p().navActiveInk : p().mutedInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {`${card().characterName} · ${card().automation.enabled ? "自动穿戴已开" : "手动穿戴"}`}
          </Text>
        </View>
      </View>
      <PillBadge
        testID={`profile-preset-list-status-${card().id}`}
        label={badge().label}
        tone={badge().tone}
      />
    </Card>
  );
}

function PresetSlotTable(props: { card: () => PresetCard }) {
  const card = () => props.card();
  const columns = (): DataTableColumn<PresetSlotRow>[] => [
    {
      key: "slot",
      label: "部位图",
      flex: 1.25,
      minWidth: 132,
      render: (row) => (
        <View
          style={{
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <SlotArtIcon
            icon={row.icon}
            slotKey={row.slotKey}
            testId={row.iconTestId}
            size={32}
            levelLabel={row.levelLabel}
            levelTestId={`profile-preset-slot-level-${row.slotKey}`}
            accessibilityLabel={row.label}
          />
          <Text
            style={{
              minWidth: 0,
              flexShrink: 1,
              fontSize: BODY,
              fontWeight: "500",
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.label}
          </Text>
        </View>
      ),
    },
    {
      key: "artifact",
      label: "绑定圣遗物",
      flex: 1.45,
      minWidth: 148,
      render: (row) => (
        <View testID={`profile-preset-slot-set-${row.slotKey}`} style={{ minWidth: 0 }}>
          <Text
            style={{
              minWidth: 0,
              flexShrink: 1,
              fontSize: BODY,
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.setName}
          </Text>
        </View>
      ),
    },
    {
      key: "mainStat",
      label: "主词条",
      flex: 1.05,
      minWidth: 108,
      render: (row) => (
        <View testID={`profile-preset-slot-main-${row.slotKey}`} style={{ minWidth: 0 }}>
          <Text
            style={{
              minWidth: 0,
              flexShrink: 1,
              fontSize: BODY,
              color: p().ink,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.mainStatLabel}
          </Text>
        </View>
      ),
    },
    {
      key: "owner",
      label: "当前归属",
      flex: 1,
      minWidth: 96,
      render: (row) => (
        <View testID={`profile-preset-slot-owner-${row.slotKey}`} style={{ minWidth: 0 }}>
          <Text
            style={{
              minWidth: 0,
              flexShrink: 1,
              fontSize: BODY,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {row.owner}
          </Text>
        </View>
      ),
    },
    {
      key: "status",
      label: "校验状态",
      numeric: true,
      flex: 1,
      minWidth: 112,
      render: (row) => (
        <PillBadge
          testID={row.statusTestId}
          label={row.statusLabel}
          tone={row.statusTone}
        />
      ),
    },
  ];
  return (
    <DataTable
      testID="profile-preset-slot-table"
      label="预设五部位圣遗物校验表"
      columns={columns()}
      rows={card().slotRows}
      rowKey={(row) => row.slotKey}
      rowTestID={(row) => `profile-preset-slot-row-${row.slotKey}`}
      minWidth={560}
    />
  );
}

function AutomationTeamBody(props: {
  team: () => AutomationPanel["team"];
  presetId: () => number;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const team = () => props.team();
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
      <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
        {team().title}
      </Text>
      <Text style={{ fontSize: BODY, color: p().mutedInk }}>
        {team().description}
      </Text>
      <If
        when={team().candidates.length > 0}
        else={
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            {team().emptyText}
          </Text>
        }
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            gap: SPACE_2,
          }}
        >
          <Each of={team().candidates} key={(candidate) => candidate.identity}>
            {(candidate) => (
              <View
                style={{
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                  minWidth: 0,
                }}
              >
                <ProfileAvatar
                  icon={() => candidate().icon ?? null}
                  size={28}
                  testID={`${candidate().testId}-avatar`}
                  accessibilityLabel={candidate().label}
                />
                <FilterChip
                  testID={candidate().testId}
                  label={candidate().label}
                  accessibilityLabel={candidate().label}
                  selected={candidate().selected}
                  onPress={() =>
                    props.run(
                      presetTeamToggle(props.presetId(), candidate().identity),
                    )
                  }
                />
              </View>
            )}
          </Each>
        </View>
      </If>
      <If when={team().hasMembers}>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            gap: SPACE_2,
          }}
        >
          <Button
            testID={team().clearTestId}
            label={team().clearLabel}
            variant="outline"
            onPress={() => props.run(presetTeamClear(props.presetId()))}
          />
        </View>
      </If>
    </View>
  );
}

function AutomationPanelBody(props: {
  panel: () => AutomationPanel;
  presetId: () => number;
  run: (action: Promise<ProfileSnapshot>) => void;
  sceneInput: Signal<string>;
}) {
  const panel = () => props.panel();
  const scene = () => panel().scene;
  const team = () => panel().team;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {scene().title}
        </Text>
        <If
          when={scene().currentSceneId !== null}
          else={
            <View testID={scene().currentEmptyTestId}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                {scene().currentEmptyText}
              </Text>
            </View>
          }
        >
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <Button
              testID={scene().addCurrentTestId}
              label={scene().addCurrentLabel}
              variant="outline"
              onPress={() => props.run(presetSceneAddCurrent(props.presetId()))}
            />
          </View>
        </If>
        <FormRow
          label="场景编号"
          testID={`${scene().inputTestId}-field`}
          labelTestID={`${scene().inputTestId}-label`}
        >
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <TextInput
              testID={scene().inputTestId}
              accessibilityLabel={scene().inputLabel}
              placeholder={scene().inputPlaceholder}
              value={props.sceneInput()}
              onChange={({ value }) => props.sceneInput.set(value)}
              style={{ width: 220, maxWidth: "100%" }}
            />
            <Button
              testID={scene().addTestId}
              label={scene().addLabel}
              variant="secondary"
              onPress={() => {
                presetSceneAdd(props.presetId(), props.sceneInput())
                  .then((next) => {
                    props.run(Promise.resolve(next));
                    if (!next.detail?.presets.error) {
                      props.sceneInput.set("");
                    }
                  })
                  .catch(() => {});
              }}
            />
          </View>
        </FormRow>
        <If when={scene().chips.length > 0}>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <Each of={scene().chips} key={(chip) => chip.sceneId}>
              {(chip) => (
                <Button
                  testID={chip().testId}
                  label={chip().label}
                  variant="outline"
                  onPress={() =>
                    props.run(
                      presetSceneRemove(props.presetId(), chip().sceneId),
                    )
                  }
                />
              )}
            </Each>
          </View>
        </If>
      </View>
      <Hairline />
      <AutomationTeamBody
        team={team}
        presetId={props.presetId}
        run={props.run}
      />
    </View>
  );
}

function PresetAutomationSection(props: {
  card: () => PresetCard;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}) {
  const card = () => props.card();
  const automation = () => card().automation;
  const sceneInput = signal("");
  return (
    <View
      testID={`${card().testId}-auto-rule`}
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
    >
      <BaseButton
        testID={automation().configTestId}
        expanded={automation().configOpen}
        accessibilityLabel="自动穿戴规则"
        accessibilityState={{ expanded: automation().configOpen }}
        onPress={() => {
          if (!card().canEdit) return;
          const wasOpen = automation().configOpen;
          if (!wasOpen) sceneInput.set("");
          props.run(presetAutoConfig(card().id));
        }}
        style={{
          width: "100%",
          minWidth: 0,
          minHeight: 36,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          transitionProperty: "background-color, border-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg, borderColor: p().mutedInk }}
        activeStyle={{ backgroundColor: p().buttonPressBg, borderColor: p().border }}
        focusVisibleStyle={focusRing()}
        disabledStyle={{ opacity: 0.5 }}
      >
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
            自动穿戴规则
          </Text>
          <PillBadge
            testID={automation().statusTestId}
            label={automation().statusLabel}
            tone={automation().enabled ? "accent" : "neutral"}
          />
          <View
            testID={automation().summaryTestId}
            style={{
              minWidth: 0,
              flexShrink: 1,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_1,
            }}
          >
            <View testID={automation().scenesTestId} style={{ minWidth: 0 }}>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                }}
              >
                {automation().scenesText.replace("场景条件：", "场景：")}
              </Text>
            </View>
            <Text style={{ fontSize: META, color: p().mutedInk }}>·</Text>
            <View testID={automation().teamTestId} style={{ minWidth: 0 }}>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                  numberOfLines: 1,
                }}
              >
                {automation().teamText.replace("队伍条件：", "队伍：")}
              </Text>
            </View>
          </View>
        </View>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <If when={automation().globalHint}>
            {(hint) => (
              <PillBadge
                testID={automation().globalHintTestId}
                label={hint()}
                tone="warning"
              />
            )}
          </If>
          <Icon
            markup={automation().configOpen ? ICON_CHEVRON_DOWN : ICON_CHEVRON_RIGHT}
            color={p().mutedInk}
            size={16}
          />
        </View>
      </BaseButton>
      <If when={automation().configOpen}>
        <ProfileNestedCard
          testID={automation().panel?.testId ?? `${card().testId}-auto-panel`}
          gap={SPACE_3}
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
            <View
              style={{
                flex: 1,
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <Text
                style={{
                  fontSize: BODY,
                  fontWeight: "500",
                  color: p().bodyInk,
                }}
              >
                启用本预设自动穿戴
              </Text>
              <If when={!automation().globalEnabled}>
                <QuietLink
                  testID={`${card().testId}-auto-global-link`}
                  label="前往首页开启总开关"
                  onPress={() => props.onNavigate?.("home")}
                />
              </If>
            </View>
            <ToggleSwitch
              testID={automation().toggleTestId}
              label={`切换预设「${card().name}」自动穿戴`}
              compact
              checked={automation().enabled}
              disabled={automation().toggleDisabled}
              onChange={() => props.run(presetAutoToggle(card().id))}
            />
          </View>
          <Hairline />
          <If when={automation().panel}>
            {(panel) => (
              <AutomationPanelBody
                panel={panel}
                presetId={() => card().id}
                run={props.run}
                sceneInput={sceneInput}
              />
            )}
          </If>
        </ProfileNestedCard>
      </If>
    </View>
  );
}

function PresetWearPickerView(props: {
  card: () => PresetCard;
  run: (action: Promise<ProfileSnapshot>) => void;
  checkingWear: Signal<boolean>;
  wearError: Signal<string | null>;
  onRequestWear: () => void;
}) {
  const card = () => props.card();
  return (
    <If when={card().wearPicker}>
      {(picker) => (
        <ProfileNestedCard testID={picker().testId}>
          <View testID={picker().titleTestId}>
            <Text
              style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}
            >
              {picker().title}
            </Text>
          </View>
          <Each of={picker().targets} key={(target) => target.identity}>
            {(target) => (
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <ProfileAvatar
                  icon={() => target().icon ?? null}
                  size={32}
                  testID={`${target().testId}-avatar`}
                  accessibilityLabel={target().label}
                />
                <View style={{ flex: 1, minWidth: 0 }}>
                  <FilterChip
                    testID={target().testId}
                    label={target().label}
                    accessibilityLabel={target().label}
                    selected={target().selected}
                    onPress={() =>
                      props.run(
                        presetWearTarget(card().id, target().identity),
                      )
                    }
                  />
                </View>
              </View>
            )}
          </Each>
          <If when={!picker().valid}>
            <View testID={picker().invalidTestId}>
              <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
                {picker().invalidText}
              </Text>
            </View>
          </If>
          <NoticeBanner
            testID="profile-preset-wear-error"
            notice={
              props.wearError()
                ? { tone: "danger", message: props.wearError() ?? "" }
                : null
            }
          />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <If when={picker().valid}>
              <Button
                testID={picker().confirmTestId}
                label={picker().confirmLabel}
                variant="secondary"
                loading={props.checkingWear()}
                onPress={props.onRequestWear}
              />
            </If>
            <Button
              testID={picker().cancelTestId}
              label={picker().cancelLabel}
              variant="secondary"
              onPress={() => props.run(presetWearCancel())}
            />
          </View>
        </ProfileNestedCard>
      )}
    </If>
  );
}

function PresetDetailCard(props: {
  card: () => PresetCard;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}) {
  const card = () => props.card();
  const wearPreview = signal<PresetWearPreview | null>(null);
  const wearError = signal<string | null>(null);
  const checkingWear = signal(false);
  const wearTrigger = signal<ViewRef | null>(null);
  effect(() => {
    const id = card().id;
    untracked(() => {
      wearPreview.set(null);
      wearError.set(null);
      checkingWear.set(false);
      void id;
    });
  });
  const requestWear = () => {
    const picker = card().wearPicker;
    if (!picker) return;
    const target = picker.targets.find((item) => item.selected);
    if (!target) return;
    checkingWear.set(true);
    wearError.set(null);
    presetWearPreview(card().id, target.identity)
      .then((preview) => {
        checkingWear.set(false);
        if (preview.ok) {
          wearPreview.set(preview);
        } else {
          wearError.set(preview.error ?? "无法预检穿戴");
        }
      })
      .catch(() => {
        checkingWear.set(false);
        wearError.set("无法预检穿戴");
      });
  };
  const confirmWear = () => {
    const preview = wearPreview();
    if (!preview) return;
    wearPreview.set(null);
    presetWearConfirm()
      .then((next) => {
        props.run(Promise.resolve(next));
        const result = next.detail?.presets.cards.find(
          (item) => item.id === card().id,
        )?.result;
        pushNotification({
          tone: "accent",
          title: "预设穿戴完成",
          message: result?.line ?? "穿戴请求已提交",
          source: "profile",
          testID: "profile-preset-wear-notification",
        });
      })
      .catch(() => {});
  };
  const previewDetails = () => {
    const preview = wearPreview();
    if (!preview) return [];
    const lines = (preview.slots ?? []).map((slot) =>
      slot.binding
        ? `${slot.label}：${slot.binding} · ${slot.detail}`
        : `${slot.label}：${slot.detail}`,
    );
    if (preview.affectedLine) lines.push(preview.affectedLine);
    return lines;
  };
  return (
    <Card
      testID={card().testId}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        padding: SPACE_4,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          justifyContent: "space-between",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_3,
          }}
        >
          <ProfileAvatar
            icon={() => card().characterIcon}
            size={44}
            testID={`preset-character-avatar-${card().characterKey}-${card().characterElementKey}`}
            accessibilityLabel={iconLabel(card().characterName, card().characterIcon)}
          />
          <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <View testID={card().nameTestId} style={{ minWidth: 0 }}>
                <Text
                  style={{
                    fontSize: DETAIL_TITLE,
                    fontWeight: "600",
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                    numberOfLines: 1,
                    textOverflow: "ellipsis",
                  }}
                >
                  {card().name}
                </Text>
              </View>
              <PillBadge
                label={card().characterName}
                tone="neutral"
                testID={`profile-preset-header-character-${card().index}`}
              />
              <If
                when={card().result}
                else={
                  <PillBadge
                    testID={`profile-preset-header-outcome-empty-${card().index}`}
                    label="尚未穿戴"
                    tone="neutral"
                  />
                }
              >
                {(result) => (
                  <PillBadge
                    testID={result().testId}
                    label={result().line}
                    tone={result().outcomeKey === "complete" ? "positive" : "warning"}
                  />
                )}
              </If>
            </View>
            <Text
              testID={`profile-preset-header-summary-${card().index}`}
              style={{
                fontSize: BODY,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {card().setSummary}
            </Text>
          </View>
        </View>
        <If when={card().gateEnabled || card().canEdit}>
          <View
            testID={`${card().testId}-actions`}
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
              minWidth: 0,
            }}
          >
            <If when={card().canEdit}>
              <Button
                testID={card().editTestId}
                label={card().editLabel}
                variant="outline"
                onPress={() => props.run(presetEdit(card().id))}
              />
            </If>
            <If when={card().canEdit}>
              <Button
                testID={card().deleteTestId}
                label={card().deleteLabel}
                icon={ICON_TRASH}
                variant="dangerQuiet"
                onPress={() => props.run(presetDeleteRequest(card().id))}
              />
            </If>
            <If when={card().gateEnabled}>
              <Button
                testID={card().wearTestId}
                label={card().wearLabel}
                icon={ICON_PLAY}
                variant="primary"
                controlRef={(node) => wearTrigger.set(node)}
                onPress={() => props.run(presetWearOpen(card().id))}
              />
            </If>
          </View>
        </If>
      </View>
      <If when={!card().gateEnabled}>
        <View testID={card().wearDisabledTestId}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {card().wearDisabledText}
          </Text>
        </View>
      </If>
      <If when={card().result?.conflicts}>
        {(conflicts) => (
          <View
            testID={`profile-preset-conflict-strip-${card().index}`}
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              justifyContent: "space-between",
              gap: SPACE_2,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().warningBorder,
              backgroundColor: p().warningBg,
            }}
          >
            <Text
              style={{
                flex: 1,
                minWidth: 0,
                fontSize: BODY,
                color: p().warningInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {conflicts().text}
            </Text>
            <PillBadge label="穿戴前核对" tone="warning" />
          </View>
        )}
      </If>
      <PresetSlotTable card={card} />
      <If when={card().result}>
        {(result) => (
          <ProfileNestedCard
            testID={`${card().testId}-result-details`}
            gap={SPACE_1}
          >
            <Each of={result().slots} key={(slot) => slot.slotKey}>
              {(slot) => (
                <Labeled testID={slot().testId}>{slot().text}</Labeled>
              )}
            </Each>
            <If when={result().affected}>
              {(affected) => (
                <Labeled testID={affected().testId}>
                  {affected().text}
                </Labeled>
              )}
            </If>
            <If when={result().conflicts}>
              {(conflicts) => (
                <Labeled testID={conflicts().testId}>
                  {conflicts().text}
                </Labeled>
              )}
            </If>
          </ProfileNestedCard>
        )}
      </If>
      <PresetWearPickerView
        card={card}
        run={props.run}
        checkingWear={checkingWear}
        wearError={wearError}
        onRequestWear={requestWear}
      />
      <PresetAutomationSection
        card={card}
        run={props.run}
        onNavigate={props.onNavigate}
      />
      <ConfirmDialog
        testID="profile-preset-wear-dialog"
        bodyTestID="profile-preset-wear-dialog-body"
        cancelTestID="profile-preset-wear-dialog-cancel"
        confirmTestID="profile-preset-wear-dialog-confirm"
        open={wearPreview() !== null}
        title={`确认穿戴「${card().name}」？`}
        description={
          wearPreview()
            ? `目标角色：${wearPreview()?.targetName ?? ""}`
            : ""
        }
        details={previewDetails()}
        cancelLabel="取消"
        confirmLabel="确认穿戴"
        destructive={false}
        width={520}
        restoreFocus={() => wearTrigger()?.focus()}
        onCancel={() => wearPreview.set(null)}
        onConfirm={confirmWear}
      />
    </Card>
  );
}

function PickerView(props: {
  picker: () => PresetPicker;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const picker = () => props.picker();
  return (
    <View
      testID={picker().testId}
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_2,
        }}
      >
        <Each of={picker().filters} key={(filter) => filter.testId}>
          {(filter) => (
            <FilterChip
              testID={filter().testId}
              label={filter().label}
              selected={filter().active}
              onPress={() => props.run(presetPickerFilter(filter().setKey))}
            />
          )}
        </Each>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_2,
        }}
      >
        <Button
          testID={picker().sortTestId}
          label={picker().sortLabel}
          variant="outline"
          onPress={() => props.run(presetPickerSort())}
        />
        <Button
          testID={picker().closeTestId}
          label={picker().closeLabel}
          variant="outline"
          onPress={() => props.run(presetPickerClose())}
        />
      </View>
      <Hairline />
      <View
        testID={picker().listTestId}
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
          {picker().listText}
        </Text>
        <Each of={picker().artifacts} key={(artifact) => artifact.index}>
          {(artifact) => (
            <SubtleCell
              testID={artifact().containerTestId}
              selected={artifact().selected}
              style={{
                width: "100%",
                padding: SPACE_2,
                borderWidth: 1,
                borderColor: artifact().selected ? p().border : p().subtleCellBorder,
                backgroundColor: artifact().selected ? p().navActiveBg : p().card,
              }}
            >
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <ProfileIcon
                  icon={() => artifact().icon}
                  testId={`${artifact().containerTestId}-icon`}
                  size={48}
                  artifact
                  accessibilityLabel={iconLabel(artifact().setName, artifact().icon)}
                />
                <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
                  <View
                    testID={artifact().summaryTestId}
                    style={{ minWidth: 0 }}
                  >
                    <Text
                      style={{
                        fontSize: BODY,
                        fontWeight: "500",
                        color: artifact().selected ? p().navActiveInk : p().ink,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {artifact().summary}
                    </Text>
                  </View>
                  <View
                    testID={`${artifact().containerTestId}-substats`}
                    style={{ minWidth: 0 }}
                  >
                    <Text
                      style={{
                        fontSize: META,
                        color: artifact().selected ? p().navActiveInk : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {artifact().substatsLabel}
                    </Text>
                  </View>
                </View>
                <Button
                  testID={artifact().selectTestId}
                  label={artifact().selectLabel}
                  variant={artifact().selected ? "outline" : "secondary"}
                  onPress={() =>
                    props.run(presetPickerSelect(artifact().index))
                  }
                />
              </View>
            </SubtleCell>
          )}
        </Each>
      </View>
    </View>
  );
}

function EditorSlotRow(props: {
  slot: () => EditorSlot;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const slot = () => props.slot();
  const selectedColor = () =>
    slot().active ? p().navActiveInk : p().ink;
  const metaColor = () =>
    slot().active ? p().navActiveInk : p().mutedInk;
  const levelLabel = () => (slot().level != null ? `+${slot().level}` : null);
  return (
    <SubtleCell
      testID={slot().testId}
      selected={slot().active}
      style={{ width: "100%", padding: SPACE_2 }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <SlotArtIcon
          icon={slot().icon}
          slotKey={slot().slotKey}
          testId={`${slot().testId}-icon`}
          size={32}
          levelLabel={levelLabel()}
          levelTestId={`${slot().testId}-level`}
          accessibilityLabel={slot().label}
        />
        <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
          <View testID={slot().summaryTestId} style={{ minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                fontWeight: "500",
                color: selectedColor(),
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {slot().summary}
            </Text>
          </View>
          <View testID={slot().selectedTestId} style={{ minWidth: 0 }}>
            <Text
              style={{
                fontSize: META,
                color: metaColor(),
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {slot().selected}
            </Text>
          </View>
        </View>
        <QuietLink
          testID={slot().warehouseTestId}
          label={slot().warehouseLabel}
          onPress={() => props.run(presetSlotWarehouse(slot().slotKey))}
        />
      </View>
    </SubtleCell>
  );
}

function PresetEditorCard(props: {
  editor: () => PresetEditor;
  run: (action: Promise<ProfileSnapshot>) => void;
  onSave: () => void;
  onCancel: () => void;
}) {
  const editor = () => props.editor();
  const nameDraft = signal(editor().name);
  effect(() => {
    const nextName = editor().name;
    untracked(() => nameDraft.set(nextName));
  });
  const activeSlot = () =>
    editor().slots.find((slot) => slot.slotKey === editor().activeSlotKey) ??
    editor().slots[0];
  return (
    <Card
      testID="profile-preset-editor"
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        padding: SPACE_4,
        alignItems: "stretch",
      }}
    >
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          justifyContent: "space-between",
          gap: SPACE_3,
        }}
      >
        <View
          style={{
            flex: 1,
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_3,
          }}
        >
          <ProfileAvatar
            icon={() => editor().characterIcon}
            size={36}
            testID="profile-preset-editor-avatar"
            accessibilityLabel={iconLabel(editor().characterName, editor().characterIcon)}
          />
          <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
            <Text
              style={{
                fontSize: DETAIL_TITLE,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {editor().title}
            </Text>
          </View>
        </View>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Button
            testID={editor().cancelTestId}
            label={editor().cancelLabel}
            variant="outline"
            onPress={props.onCancel}
          />
          <Button
            testID={editor().saveTestId}
            label={editor().saveLabel}
            variant="primary"
            onPress={props.onSave}
          />
        </View>
      </View>
      <CompactField
        label={editor().nameLabel}
        testID={`${editor().nameTestId}-field`}
        labelTestID={`${editor().nameTestId}-label`}
      >
        <TextInput
          testID={editor().nameTestId}
          accessibilityLabel={editor().nameLabel}
          placeholder={editor().namePlaceholder}
          value={nameDraft()}
          onChange={({ value }) => {
            nameDraft.set(value);
            presetSetName(value);
          }}
          style={{ width: 360, maxWidth: "100%" }}
        />
      </CompactField>
      <View
        testID="profile-preset-editor-split"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: "minmax(220px, 0.85fr) minmax(0, 1.15fr)",
          alignItems: "flex-start",
          gap: SPACE_3,
        }}
      >
        <View
          testID="profile-preset-editor-slots"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          <Text style={{ fontSize: META, fontWeight: "500", color: p().mutedInk }}>
            五部位绑定
          </Text>
          <Each of={editor().slots} key={(slot) => slot.slotKey}>
            {(slot) => (
              <EditorSlotRow slot={slot} run={props.run} />
            )}
          </Each>
        </View>
        <ProfileNestedCard
          testID="profile-preset-editor-candidates"
          gap={SPACE_2}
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
            <View style={{ flex: 1, minWidth: 140, flexDirection: "row", alignItems: "center", gap: SPACE_2 }}>
              <View
                testID={
                  editor().picker?.titleTestId ??
                  "profile-preset-editor-candidates-title"
                }
                style={{ minWidth: 0 }}
              >
                <Text
                  style={{
                    fontSize: BODY,
                    fontWeight: "500",
                    color: p().ink,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`仓库候选：${editor().activeSlotLabel}`}
                </Text>
              </View>
            </View>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <Button
                testID={activeSlot().currentTestId}
                label={activeSlot().currentLabel}
                variant="secondary"
                onPress={() =>
                  props.run(presetSlotCurrent(activeSlot().slotKey))
                }
              />
              <Button
                testID={activeSlot().clearTestId}
                label={activeSlot().clearLabel}
                variant="secondary"
                onPress={() => props.run(presetSlotClear(activeSlot().slotKey))}
              />
            </View>
          </View>
          <If
            when={editor().picker}
            else={
              <Text
                testID="profile-preset-editor-candidates-empty"
                style={{ fontSize: BODY, color: p().mutedInk }}
              >
                未展开仓库候选
              </Text>
            }
          >
            {(picker) => <PickerView picker={picker} run={props.run} />}
          </If>
        </ProfileNestedCard>
      </View>
    </Card>
  );
}

export interface PresetWearBoardProps {
  snapshot: () => ProfileSnapshot;
  filter: Signal<string>;
  selectedId: Signal<number | null>;
  selectNew: Signal<boolean>;
  onCreate: () => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}

function PresetWearBoardContent(props: {
  detail: () => CharacterDetail;
  filter: Signal<string>;
  selectedId: Signal<number | null>;
  selectNew: Signal<boolean>;
  onCreate: () => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate?: (page: PageKey) => void;
}) {
  const detail = () => props.detail();
  const presets = () => detail().presets;
  const visibleCards = () => {
    const cards = presets().cards;
    const current = props.filter();
    return current === "all"
      ? cards
      : cards.filter((card) => card.characterIdentity === current);
  };
  const selectedCard = () => {
    const visible = visibleCards();
    if (visible.length === 0) return null;
    const selected = props.selectedId();
    return visible.find((card) => card.id === selected) ?? visible[0];
  };
  let knownIds: Set<number> | null = null;
  effect(() => {
    const visible = visibleCards();
    const current = props.selectedId();
    if (visible.length === 0) {
      if (current !== null) {
        untracked(() => props.selectedId.set(null));
      }
      return;
    }
    if (!visible.some((card) => card.id === current)) {
      untracked(() => props.selectedId.set(visible[0].id));
    }
  });
  effect(() => {
    const cards = presets().cards;
    if (knownIds === null) {
      knownIds = new Set(cards.map((card) => card.id));
      return;
    }
    const added = cards.filter((card) => !knownIds?.has(card.id));
    knownIds = new Set(cards.map((card) => card.id));
    if (added.length > 0 && props.selectNew()) {
      const newest = added[added.length - 1];
      untracked(() => {
        props.selectNew.set(false);
        props.selectedId.set(newest.id);
      });
    }
  });
  const deleteConfirm = () => presets().confirmDelete;
  return (
    <View
      testID="profile-character-detail-presets"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <NoticeBanner
        testID="profile-preset-warehouse-error"
        notice={presets().warehouseError}
      />
      <If when={presets().listError}>
        {(error) => (
          <NoticeBanner
            testID="profile-preset-list-error"
            notice={{ tone: "danger", message: error() }}
          />
        )}
      </If>
      <View
        testID="preset-selected-wear"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: stackedLayout()
            ? "minmax(0, 1fr)"
            : "364px minmax(0, 1fr)",
          alignItems: "start",
          gap: SPACE_3,
        }}
      >
        <ProfileSectionCard
          testID="preset-list-card"
          title="圣遗物预设列表"
          titleTestID="preset-list-title"
          gap={SPACE_2}
          actions={
            <View testID="preset-list-count" style={{ minWidth: 0 }}>
              <Text
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`${visibleCards().length} 套`}
              </Text>
            </View>
          }
        >
          <Each of={visibleCards()} key={(card) => String(card.id)}>
            {(card) => (
              <PresetListItem
                card={card}
                selected={selectedCard()?.id === card().id}
                onSelect={() => {
                  if (presets().editor) return;
                  props.selectedId.set(card().id);
                }}
              />
            )}
          </Each>
        </ProfileSectionCard>
        <If
          when={presets().editor}
          else={
            <If
              when={selectedCard()}
              else={
                <EmptyState
                  testID="profile-character-detail-preset-empty"
                  title={presets().emptyTitle}
                  action={
                    presets().writable ? (
                      <Button
                        testID="profile-preset-empty-create"
                        label={presets().createLabel}
                        variant="primary"
                        onPress={props.onCreate}
                      />
                    ) : undefined
                  }
                />
              }
            >
              {(card) => (
                <PresetDetailCard
                  card={card}
                  run={props.run}
                  onNavigate={props.onNavigate}
                />
              )}
            </If>
          }
        >
          {(editor) => (
            <PresetEditorCard
              editor={editor}
              run={props.run}
              onSave={() => {
                props.selectNew.set(true);
                props.run(presetSave());
              }}
              onCancel={() => {
                props.selectNew.set(false);
                props.run(presetCloseEditor());
              }}
            />
          )}
        </If>
      </View>
      <NoticeBanner testID="profile-preset-error" notice={presets().error} />
      <NoticeBanner testID="profile-preset-notice" notice={presets().notice} />
      <ConfirmDialog
        testID={deleteConfirm()?.dialogTestId ?? "profile-preset-delete-dialog"}
        bodyTestID="profile-preset-delete-body"
        cancelTestID={deleteConfirm()?.cancelTestId ?? "profile-preset-delete-cancel"}
        confirmTestID={
          deleteConfirm()?.confirmTestId ?? "profile-preset-delete-confirm"
        }
        open={deleteConfirm() !== null}
        title={deleteConfirm()?.title ?? ""}
        description={deleteConfirm()?.description ?? ""}
        cancelLabel={deleteConfirm()?.cancelLabel ?? "取消"}
        confirmLabel={deleteConfirm()?.confirmLabel ?? "确认删除"}
        destructive
        onCancel={() => props.run(presetDeleteCancel())}
        onConfirm={() => props.run(presetDeleteConfirm())}
      />
    </View>
  );
}

/** Wear section main split: preset list card + detail/checklist or editor. */
export function PresetWearBoard(props: PresetWearBoardProps) {
  const snapshot = () => props.snapshot();
  const detail = () => snapshot().detail;
  const roster = (): RosterSnapshot => snapshot().roster;
  return (
    <If
      when={detail()}
      else={
        <If when={roster().state === "empty" || roster().state === "noUid"}>
          <EmptyState
            testID="preset-no-roster-empty"
            title="已拥有角色尚未同步"
            action={
              <Button
                testID="preset-no-roster-cta"
                label="前往首页"
                variant="primary"
                onPress={() => props.onNavigate?.("home")}
              />
            }
          />
        </If>
      }
    >
      {(current) => (
        <PresetWearBoardContent
          detail={current}
          filter={props.filter}
          selectedId={props.selectedId}
          selectNew={props.selectNew}
          onCreate={props.onCreate}
          run={props.run}
          onNavigate={props.onNavigate}
        />
      )}
    </If>
  );
}
