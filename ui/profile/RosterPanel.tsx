//! Owned roster list, character detail, artifact slots and preset editor.

import { Text, View, effect, signal, untracked, type Signal } from "nsh";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  CompactField,
  ConfirmDialog,
  EmptyState,
  FormRow,
  Hairline,
  Icon,
  NoticeBanner,
  PillBadge,
  SelectableButton,
  TextInput,
  ToggleSwitch,
} from "../design/components";
import { ICON_CHEVRON_RIGHT } from "../design/icons";
import { SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, DETAIL_TITLE, META } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { PageKey } from "../shell/navigation";
import {
  backToRoster,
  presetAutoConfig,
  presetAutoToggle,
  presetCloseEditor,
  presetCreate,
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
  presetWearTarget,
  selectProfileCharacter,
} from "./bridge";
import {
  DetailField,
  Labeled,
  ProfileIcon,
  ProfileNestedCard,
  ProfileSectionCard,
  iconLabel,
} from "./parts";
import type {
  ArtifactsSnapshot,
  AutomationPanel,
  CharacterDetail,
  PresetCard,
  PresetEditor,
  PresetPicker,
  PresetsSnapshot,
  ProfileSnapshot,
  ProfileStatus,
  RosterCard,
} from "./types";

interface PanelProps {
  snapshot: () => ProfileSnapshot;
  apply: (next: ProfileSnapshot) => void;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}

export function RosterPanel(props: PanelProps) {
  const detail = () => props.snapshot().detail;
  return (
    <View
      testID="profile-roster-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <If
        when={detail()}
        else={
          <RosterList
            snapshot={props.snapshot}
            run={props.run}
            onNavigate={props.onNavigate}
          />
        }
      >
        {(character) => (
          <CharacterDetailView
            detail={character}
            run={props.run}
            onNavigate={props.onNavigate}
          />
        )}
      </If>
    </View>
  );
}

function RosterList(props: {
  snapshot: () => ProfileSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const roster = () => props.snapshot().roster;
  return (
    <If
      when={roster().state === "list"}
      else={
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <If when={roster().state === "noUid"}>
            <EmptyState
              testID="roster-no-uid-empty-state"
              title="尚未选择游戏 UID"
              action={
                <Button
                  testID="roster-no-uid-cta"
                  label="前往账号管理"
                  variant="primary"
                  onPress={() => props.onNavigate("account")}
                />
              }
            />
          </If>
          <If when={roster().state === "empty"}>
            <EmptyState
              testID="roster-empty-state"
              title="已拥有角色尚未同步"
              action={
                <Button
                  testID="roster-empty-cta"
                  label="前往首页"
                  variant="primary"
                  onPress={() => props.onNavigate("home")}
                />
              }
            />
          </If>
          <If when={roster().state === "error"}>
            <AlertBanner tone="danger" message={roster().error ?? ""} />
          </If>
        </View>
      }
    >
      {() => (
        <View
          testID="roster-list"
          style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
        >
          <SnapshotStatusStrip
            testID="roster-status-strip"
            resyncTestID="roster-status-resync"
            status={() => roster().status}
            onNavigate={props.onNavigate}
          />
          <View
            testID="roster-grid"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit, minmax(240px, 340px))",
              justifyContent: "center",
              alignItems: "stretch",
              gap: SPACE_3,
            }}
          >
            <Each of={roster().cards} key={(card) => card.identity}>
              {(card) => (
                <RosterCardButton
                  card={card}
                  onOpen={() =>
                    props.run(selectProfileCharacter(card().identity))
                  }
                />
              )}
            </Each>
          </View>
        </View>
      )}
    </If>
  );
}

function RosterCardButton(props: {
  card: () => RosterCard;
  onOpen: () => void;
}) {
  return (
    <Card
      testID={props.card().testIdOpen}
      accessibilityLabel={`查看详情：${props.card().name}`}
      onPress={props.onOpen}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        flexDirection: "column",
        alignItems: "stretch",
        overflow: "hidden",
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
          icon={() => props.card().icon}
          testId={props.card().testIdIcon}
          size={44}
          accessibilityLabel={iconLabel(props.card().name, props.card().icon)}
        />
        <View style={{ flex: 1, minWidth: 0 }}>
          <Text
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
            }}
          >
            {props.card().name}
          </Text>
        </View>
        <If when={props.card().elementBadge}>
          {(badge) => <PillBadge label={badge()} tone="neutral" />}
        </If>
      </View>
      <Text style={{ fontSize: BODY, color: p().bodyInk, fontVariant: ["tabular-nums"] }}>
        {props.card().levelLine}
      </Text>
      <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
        {props.card().talentLine}
      </Text>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "flex-end",
        }}
      >
        <Icon markup={ICON_CHEVRON_RIGHT} color={p().mutedInk} size={16} />
      </View>
    </Card>
  );
}

function SnapshotStatusStrip(props: {
  testID: string;
  resyncTestID: string;
  status: () => ProfileStatus | null | undefined;
  onNavigate: (page: PageKey) => void;
}) {
  const status = () => props.status();
  return (
    <Card
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_3,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
      }}
    >
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_3,
        }}
      >
        <If when={status()?.staleLabel || null}>
          {(label) => <PillBadge label={label()} tone="warning" />}
        </If>
        <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_1 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>来源</Text>
          <Text style={{ fontSize: BODY, color: p().ink }}>
            {status()?.source ?? "内置抓包"}
          </Text>
        </View>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <Text style={{ fontSize: META, color: p().mutedInk }}>上次采集</Text>
          <If
            when={status()?.known}
            else={
              <Text style={{ fontSize: BODY, color: p().bodyInk }}>未知时间</Text>
            }
          >
            <Text
              style={{
                fontSize: CONTROL,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {status()?.display ?? ""}
            </Text>
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {status()?.relative ?? ""}
            </Text>
          </If>
        </View>
      </View>
      <Button
        testID={props.resyncTestID}
        label="前往首页重新同步"
        variant="secondary"
        onPress={() => props.onNavigate("home")}
      />
    </Card>
  );
}

function CharacterDetailView(props: {
  detail: () => CharacterDetail;
  run: (action: Promise<ProfileSnapshot>) => void;
  onNavigate: (page: PageKey) => void;
}) {
  const detail = () => props.detail();
  return (
    <View
      testID="profile-character-detail"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <View style={{ width: "100%", minWidth: 0, flexDirection: "row" }}>
        <Button
          testID="profile-character-detail-back"
          label="返回已拥有角色"
          variant="secondary"
          onPress={() => props.run(backToRoster())}
        />
      </View>
      <ProfileSectionCard
        testID="profile-character-detail-summary"
        gap={SPACE_3}
      >
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_3,
          }}
        >
          <ProfileIcon
            icon={() => detail().icon}
            testId="profile-character-detail-icon"
            size={72}
            accessibilityLabel={iconLabel(detail().name, detail().icon)}
          />
          <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
            <View testID="profile-character-detail-name">
              <Text
                role="header"
                accessibilityLevel={2}
                style={{
                  fontSize: DETAIL_TITLE,
                  fontWeight: "600",
                  color: p().ink,
                }}
              >
                {detail().title}
              </Text>
            </View>
            <Text
              style={{
                fontSize: BODY,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {detail().muted}
            </Text>
          </View>
        </View>
        <Hairline />
        <View
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
            gap: SPACE_3,
          }}
        >
          <DetailField
            testID="profile-character-detail-element"
            line={detail().elementLine}
          />
          <DetailField
            testID="profile-character-detail-level"
            line={detail().levelLine}
          />
          <DetailField
            testID="profile-character-detail-constellation"
            line={detail().constellationLine}
          />
          <DetailField
            testID="profile-character-detail-talents"
            line={detail().talentsLine}
          />
        </View>
        <Hairline />
        <View
          testID="profile-character-detail-proxy"
          style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
        >
          <CardHeading>游戏内代理</CardHeading>
          <DetailField
            testID="profile-character-detail-proxy-status"
            line={detail().proxy.statusLine}
          />
          <DetailField
            testID="profile-character-detail-proxy-detail"
            line={detail().proxy.detailLine}
          />
          <If when={detail().proxy.readOnlyHint}>
            {(hint) => (
              <DetailField
                testID="profile-character-detail-readonly"
                line={hint()}
              />
            )}
          </If>
        </View>
        <If when={detail().libraryLink}>
          {(link) => (
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <Hairline />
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
                  testID={link().testId}
                  label={link().label}
                  variant="secondary"
                  onPress={() =>
                    openEncyclopediaDetail(
                      { category: link().category, slug: link().slug },
                      { trailName: link().name },
                    )
                  }
                />
              </View>
            </View>
          )}
        </If>
      </ProfileSectionCard>
      <SnapshotStatusStrip
        testID="profile-character-detail-status-strip"
        resyncTestID="profile-character-detail-resync"
        status={() => detail().status}
        onNavigate={props.onNavigate}
      />
      <ArtifactsSection artifacts={() => detail().artifacts} />
      <PresetsSection presets={() => detail().presets} run={props.run} />
    </View>
  );
}

function ArtifactsSection(props: { artifacts: () => ArtifactsSnapshot }) {
  const artifacts = () => props.artifacts();
  return (
    <ProfileSectionCard
      testID="profile-character-detail-artifacts"
      gap={SPACE_2}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <CardHeading>当前圣遗物（最近快照）</CardHeading>
        <If when={!artifacts().error && artifacts().hasSnapshot}>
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
            <Labeled testID="profile-character-detail-artifact-time">
              {artifacts().capturedText ?? ""}
            </Labeled>
            <If when={artifacts().staleLabel || null}>
              {(label) => <PillBadge label={label()} tone="warning" />}
            </If>
          </View>
        </If>
      </View>
      <If when={artifacts().error}>
        {(error) => <AlertBanner tone="danger" message={error()} />}
      </If>
      <If when={!artifacts().error && !artifacts().hasSnapshot}>
        <Labeled testID="profile-character-detail-artifact-empty">
          {artifacts().emptyText}
        </Labeled>
      </If>
      <If when={!artifacts().error && artifacts().hasSnapshot}>
        <ProfileNestedCard
          testID="profile-character-detail-artifact-list"
          gap={SPACE_2}
        >
          <Each of={artifacts().slots} key={(slot) => slot.slotKey}>
            {(slot, index) => (
              <>
                <If when={index() > 0}>
                  <Hairline />
                </If>
                <If
                  when={slot().hasArtifact}
                  else={
                    <Labeled testID={slot().testId}>{slot().content}</Labeled>
                  }
                >
                  <View
                    testID={slot().testId}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_2,
                    }}
                  >
                    <ProfileIcon
                      icon={() => slot().icon}
                      testId={slot().iconTestId ?? `${slot().testId}-icon`}
                      size={28}
                      artifact
                    />
                    <Labeled testID={`${slot().testId}-text`}>
                      {slot().content}
                    </Labeled>
                  </View>
                </If>
              </>
            )}
          </Each>
        </ProfileNestedCard>
      </If>
      <If when={artifacts().refreshed}>
        {(refreshed) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Hairline />
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <Text
                style={{
                  fontSize: CONTROL,
                  fontWeight: "500",
                  color: p().ink,
                }}
              >
                {refreshed().title}
              </Text>
              <Each of={refreshed().slots} key={(slot) => slot.slotKey}>
                {(slot) => (
                  <Labeled testID={slot().testId}>{slot().content}</Labeled>
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
    </ProfileSectionCard>
  );
}

function PresetsSection(props: {
  presets: () => PresetsSnapshot;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const presets = () => props.presets();
  const confirm = () => presets().confirmDelete;
  return (
    <View
      testID="profile-character-detail-presets"
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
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
        <CardHeading>圣遗物预设</CardHeading>
        <If
          when={!presets().writable}
          else={
            <If when={!presets().editor}>
              <Button
                testID="profile-character-detail-preset-create"
                label={presets().createLabel}
                variant="secondary"
                onPress={() => props.run(presetCreate())}
              />
            </If>
          }
        >
          <View testID="profile-character-detail-preset-create-disabled">
            <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
              {presets().disabledLabel}
            </Text>
          </View>
        </If>
      </View>
      <NoticeBanner
        testID="profile-preset-warehouse-error"
        notice={presets().warehouseError}
      />
      <If when={!presets().writable && presets().readonlyText}>
        {(text) => (
          <View testID="profile-character-detail-preset-readonly">
            <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
              {text()}
            </Text>
          </View>
        )}
      </If>
      <NoticeBanner testID="profile-preset-error" notice={presets().error} />
      <NoticeBanner testID="profile-preset-notice" notice={presets().notice} />
      <If when={presets().listError}>
        {(error) => <AlertBanner tone="danger" message={error()} />}
      </If>
      <If when={presets().empty}>
        <EmptyState
          testID="profile-character-detail-preset-empty"
          title={presets().emptyTitle}
          message={presets().emptyDescription}
        />
      </If>
      <Each of={presets().cards} key={(card) => String(card.id)}>
        {(card) => (
          <PresetCardView
            card={card}
            writable={() => presets().writable}
            run={props.run}
          />
        )}
      </Each>
      <If when={presets().editor}>
        {(editor) => (
          <PresetEditorView editor={editor} run={props.run} />
        )}
      </If>
      <ConfirmDialog
        testID={confirm()?.dialogTestId ?? "profile-preset-delete-dialog"}
        bodyTestID="profile-preset-delete-body"
        cancelTestID={confirm()?.cancelTestId ?? "profile-preset-delete-cancel"}
        confirmTestID={
          confirm()?.confirmTestId ?? "profile-preset-delete-confirm"
        }
        open={confirm() !== null}
        title={confirm()?.title ?? ""}
        description={confirm()?.description ?? ""}
        cancelLabel={confirm()?.cancelLabel ?? "取消"}
        confirmLabel={confirm()?.confirmLabel ?? "确认删除"}
        destructive
        onCancel={() => props.run(presetDeleteCancel())}
        onConfirm={() => props.run(presetDeleteConfirm())}
      />
    </View>
  );
}

function PresetCardView(props: {
  card: () => PresetCard;
  writable: () => boolean;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const card = () => props.card();
  const automation = () => card().automation;
  const sceneInput = signal("");
  return (
    <Card
      testID={card().testId}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        padding: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <View testID={card().nameTestId}>
          <Text
            style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
          >
            {card().name}
          </Text>
        </View>
        <Labeled testID={card().slotsTestId}>{card().slots}</Labeled>
      </View>
      <Hairline />
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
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
          <Labeled testID={automation().statusTestId}>
            {automation().statusText}
          </Labeled>
          <ToggleSwitch
            testID={automation().toggleTestId}
            label={`切换预设「${card().name}」自动穿戴`}
            compact
            checked={automation().enabled}
            disabled={automation().toggleDisabled}
            onChange={() => props.run(presetAutoToggle(card().id))}
          />
        </View>
        <Labeled testID={automation().scenesTestId}>
          {automation().scenesText}
        </Labeled>
        <Labeled testID={automation().teamTestId}>
          {automation().teamText}
        </Labeled>
        <If when={props.writable()}>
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
              testID={automation().configTestId}
              label={automation().configLabel}
              variant="secondary"
              onPress={() => {
                const wasOpen = card().automation.configOpen;
                if (!wasOpen) sceneInput.set("");
                props.run(presetAutoConfig(card().id));
              }}
            />
          </View>
        </If>
        <If when={automation().panel}>
          {(panel) => (
            <AutomationPanelView
              panel={panel}
              presetId={() => card().id}
              run={props.run}
              sceneInput={sceneInput}
            />
          )}
        </If>
      </View>
      <If when={card().result}>
        {(result) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Hairline />
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
              <Labeled testID={result().testId}>{result().line}</Labeled>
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
            </View>
          </View>
        )}
      </If>
      <If when={card().gateEnabled}>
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
            testID={card().wearTestId}
            label={card().wearLabel}
            variant="secondary"
            onPress={() => props.run(presetWearOpen(card().id))}
          />
        </View>
      </If>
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
                <SelectableButton
                  testID={target().testId}
                  label={target().label}
                  selected={target().selected}
                  fullWidth
                  align="start"
                  onPress={() =>
                    props.run(presetWearTarget(card().id, target().identity))
                  }
                />
              )}
            </Each>
            <If when={!picker().valid}>
              <View testID={picker().invalidTestId}>
                <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
                  {picker().invalidText}
                </Text>
              </View>
            </If>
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
                  onPress={() => props.run(presetWearConfirm())}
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
      <If when={!card().gateEnabled}>
        <View testID={card().wearDisabledTestId}>
          <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
            {card().wearDisabledText}
          </Text>
        </View>
      </If>
      <If when={card().canEdit}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Hairline />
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
              testID={card().editTestId}
              label={card().editLabel}
              variant="secondary"
              onPress={() => props.run(presetEdit(card().id))}
            />
            <Button
              testID={card().deleteTestId}
              label={card().deleteLabel}
              variant="dangerQuiet"
              onPress={() => props.run(presetDeleteRequest(card().id))}
            />
          </View>
        </View>
      </If>
    </Card>
  );
}

function AutomationPanelView(props: {
  panel: () => AutomationPanel;
  presetId: () => number;
  run: (action: Promise<ProfileSnapshot>) => void;
  sceneInput: Signal<string>;
}) {
  const panel = () => props.panel();
  const scene = () => panel().scene;
  const team = () => panel().team;
  return (
    <ProfileNestedCard testID={panel().testId} gap={SPACE_3}>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {scene().title}
        </Text>
        <If
          when={scene().currentSceneId !== null}
          else={
            <View testID={scene().currentEmptyTestId}>
              <Text style={{ fontSize: CONTROL, color: p().mutedInk }}>
                {scene().currentEmptyText}
              </Text>
            </View>
          }
        >
          <View style={{ width: "100%", minWidth: 0, flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID={scene().addCurrentTestId}
              label={scene().addCurrentLabel}
              variant="secondary"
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
                  variant="secondary"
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
                <SelectableButton
                  testID={candidate().testId}
                  label={candidate().label}
                  selected={candidate().selected}
                  onPress={() =>
                    props.run(
                      presetTeamToggle(props.presetId(), candidate().identity),
                    )
                  }
                />
              )}
            </Each>
          </View>
        </If>
        <If when={team().hasMembers}>
          <View style={{ width: "100%", minWidth: 0, flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID={team().clearTestId}
              label={team().clearLabel}
              variant="secondary"
              onPress={() => props.run(presetTeamClear(props.presetId()))}
            />
          </View>
        </If>
      </View>
    </ProfileNestedCard>
  );
}

function PresetEditorView(props: {
  editor: () => PresetEditor;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const editor = () => props.editor();
  const nameDraft = signal(editor().name);
  effect(() => {
    const nextName = editor().name;
    untracked(() => nameDraft.set(nextName));
  });
  return (
    <ProfileSectionCard
      testID="profile-preset-editor"
      title={editor().title}
      gap={SPACE_3}
    >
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
      <Hairline />
      <ProfileNestedCard testID="profile-preset-editor-slots" gap={SPACE_2}>
        <Each of={editor().slots} key={(slot) => slot.slotKey}>
          {(slot, index) => (
            <View
              testID={slot().testId}
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <If when={index() > 0}>
                <Hairline />
              </If>
              <View
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_2,
                }}
              >
                <If when={slot().icon}>
                  <ProfileIcon
                    icon={() => slot().icon}
                    testId={`${slot().testId}-icon`}
                    size={28}
                    artifact
                    accessibilityLabel={iconLabel(slot().label, slot().icon)}
                  />
                </If>
                <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                  <Labeled testID={slot().summaryTestId}>
                    {slot().summary}
                  </Labeled>
                  <Labeled testID={slot().selectedTestId}>
                    {slot().selected}
                  </Labeled>
                </View>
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
                  testID={slot().warehouseTestId}
                  label={slot().warehouseLabel}
                  variant="secondary"
                  onPress={() =>
                    props.run(presetSlotWarehouse(slot().slotKey))
                  }
                />
                <Button
                  testID={slot().currentTestId}
                  label={slot().currentLabel}
                  variant="secondary"
                  onPress={() => props.run(presetSlotCurrent(slot().slotKey))}
                />
                <Button
                  testID={slot().clearTestId}
                  label={slot().clearLabel}
                  variant="secondary"
                  onPress={() => props.run(presetSlotClear(slot().slotKey))}
                />
              </View>
            </View>
          )}
        </Each>
      </ProfileNestedCard>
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
          testID={editor().saveTestId}
          label={editor().saveLabel}
          variant="primary"
          onPress={() => props.run(presetSave())}
        />
        <Button
          testID={editor().cancelTestId}
          label={editor().cancelLabel}
          variant="secondary"
          onPress={() => props.run(presetCloseEditor())}
        />
      </View>
      <If when={editor().picker}>
        {(picker) => <PickerView picker={picker} run={props.run} />}
      </If>
    </ProfileSectionCard>
  );
}

function PickerView(props: {
  picker: () => PresetPicker;
  run: (action: Promise<ProfileSnapshot>) => void;
}) {
  const picker = () => props.picker();
  return (
    <ProfileNestedCard testID={picker().testId} gap={SPACE_2}>
      <View testID={picker().titleTestId}>
        <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
          {picker().title}
        </Text>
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
        <Each of={picker().filters} key={(filter) => filter.testId}>
          {(filter) => (
            <SelectableButton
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
          variant="secondary"
          onPress={() => props.run(presetPickerSort())}
        />
        <Button
          testID={picker().closeTestId}
          label={picker().closeLabel}
          variant="secondary"
          onPress={() => props.run(presetPickerClose())}
        />
      </View>
      <Hairline />
      <View
        testID={picker().listTestId}
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          {picker().listText}
        </Text>
        <Each of={picker().artifacts} key={(artifact) => artifact.index}>
          {(artifact, index) => (
            <View
              testID={artifact().containerTestId}
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
            >
              <If when={index() > 0}>
                <Hairline />
              </If>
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
                  size={32}
                  artifact
                  accessibilityLabel={iconLabel(
                    artifact().summary,
                    artifact().icon,
                  )}
                />
                <View style={{ flex: 1, minWidth: 0 }}>
                  <Labeled testID={artifact().summaryTestId}>
                    {artifact().summary}
                  </Labeled>
                </View>
                <Button
                  testID={artifact().selectTestId}
                  label={artifact().selectLabel}
                  variant="secondary"
                  onPress={() =>
                    props.run(presetPickerSelect(artifact().index))
                  }
                />
              </View>
            </View>
          )}
        </Each>
      </View>
    </ProfileNestedCard>
  );
}
