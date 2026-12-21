//! TSX achievement management page: offline Simplified Chinese catalog,
//! collection progress, multi-stage groups, manual marks and UIAF exchange.

import { Scroll, Text, View, computed, linkedSignal, reduceMotion, signal } from "nsh";
import type { ViewRef } from "nsh";
import { Button as BaseButton, Input } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  EmptyState,
  Icon,
  ModalDialog,
  PillBadge,
  ProgressBar,
} from "../design/components";
import {
  ICON_CHECK_SQUARE,
  ICON_CHEVRON_DOWN,
  ICON_MINUS_SQUARE,
  ICON_SQUARE,
  ICON_TROPHY,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { LinkRef } from "../encyclopedia/types";
import {
  browseAchievements,
  cancelAchievementsImport,
  commitAchievementsImport,
  exportAchievementsUiaf,
  openUiafSpec,
  pickAchievementsFile,
  previewAchievementsImport,
  readAchievementsImport,
  toggleAchievements,
} from "./bridge";
import type {
  AchievementBrowseResponse,
  AchievementCollectionItem,
  AchievementCollectionsProjection,
  AchievementGroupProjection,
  AchievementNotice,
  AchievementRowProjection,
} from "./types";

export interface AchievementsPageProps {
  active: () => boolean;
  uid: () => string | null;
  onOpenAccount: () => void;
}

interface FilterState {
  category: "all" | "outside" | number;
  version: string | null;
  completed: boolean | null;
  hiddenOnly: boolean;
}

interface PendingChoice {
  token: number;
  declaredUid: string | null;
  recordCount: number;
  uids: string[];
  declaredMissing: boolean;
  previews: {
    uid: string;
    summary?: string;
    overlap?: string;
    error?: string;
  }[];
}

interface NoticeRecord {
  uid: string;
  notice: AchievementNotice;
}

const PAGE_SIZE = 30;

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function motionMs(ms: number): number {
  return reduceMotion() ? 0 : ms;
}

function toneForNotice(tone: string): Tone {
  switch (tone) {
    case "accent":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}

function NoticeBanner(props: { notice: () => AchievementNotice | null | undefined; testID?: string }) {
  return (
    <If when={props.notice()}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={toneForNotice(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
  );
}

function CheckboxToggle(props: {
  testID: string;
  label: string;
  checked: boolean | "mixed";
  onPress: () => void;
}) {
  const icon = () =>
    props.checked === true
      ? ICON_CHECK_SQUARE
      : props.checked === "mixed"
        ? ICON_MINUS_SQUARE
        : ICON_SQUARE;
  const ink = () => (props.checked === true ? p().accent : p().mutedInk);
  return (
    <BaseButton
      testID={props.testID}
      role="checkbox"
      accessibilityLabel={props.label}
      accessibilityState={{ checked: props.checked }}
      onPress={props.onPress}
      style={{
        width: 28,
        height: 28,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: RADIUS_CONTROL,
        backgroundColor: "transparent",
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().navActiveBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Icon markup={icon()} color={ink()} size={16} />
    </BaseButton>
  );
}

function AchievementRow(props: {
  row: () => AchievementRowProjection;
  onToggle: (ids: number[], completed: boolean) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row();
  return (
    <View
      testID={row().rowTestId}
      style={{
        width: "100%",
        minWidth: 0,
        paddingVertical: SPACE_2,
        gap: SPACE_1,
      }}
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
          <CheckboxToggle
            testID={row().toggleTestId}
            label={row().toggleLabel}
            checked={row().completed}
            onPress={() => props.onToggle(row().toggleIds, !row().completed)}
          />
          <Text
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              minWidth: 0,
            }}
          >
            {row().title}
          </Text>
          <If when={row().completed}>
            <PillBadge label={row().badgeLabel ?? "已完成"} tone="accent" />
          </If>
          <If when={row().stageBadge != null}>
            <PillBadge label={row().stageBadge ?? ""} tone="neutral" />
          </If>
          <If when={row().hidden}>
            <PillBadge label="隐藏" tone="highlight" />
          </If>
        </View>
        <If when={row().reward != null}>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
              flexShrink: 0,
            }}
          >
            {`原石 ${row().reward ?? 0}`}
          </Text>
        </If>
      </View>
      <If when={row().description != null}>
        <Text style={{ width: "100%", minWidth: 0, fontSize: BODY, color: p().mutedInk }}>
          {row().description ?? ""}
        </Text>
      </If>
      <If when={row().metaLine != null}>
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {row().metaLine ?? ""}
        </Text>
      </If>
      <If when={row().completionDetails != null}>
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {row().completionDetails ?? ""}
        </Text>
      </If>
      <If
        when={row().link}
        else={
          <If when={row().missingText != null}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>{row().missingText ?? ""}</Text>
          </If>
        }
      >
        {(link) => (
          <Button
            testID={link().testId}
            label="查看资料"
            variant="secondary"
            onPress={() => props.onOpenDetail(link())}
            style={{
              alignSelf: "flex-start",
              minHeight: 28,
              paddingHorizontal: SPACE_2,
              paddingVertical: SPACE_1,
            }}
          />
        )}
      </If>
    </View>
  );
}

function AchievementGroup(props: {
  group: () => AchievementGroupProjection;
  onToggle: (ids: number[], completed: boolean) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const group = () => props.group();
  return (
    <If
      when={group().multiStage}
      else={
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
          <Each of={group().rows} key={(row) => row.id}>
            {(row, index) => (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                <If when={index() > 0}>
                  <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
                </If>
                <AchievementRow row={() => row()} onToggle={props.onToggle} onOpenDetail={props.onOpenDetail} />
              </View>
            )}
          </Each>
        </View>
      }
    >
      <View
        testID={group().groupTestId}
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_3,
          borderRadius: RADIUS_CONTROL,
          backgroundColor: p().control,
          gap: SPACE_2,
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
          <Text
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {group().headerText ?? ""}
          </Text>
          <CheckboxToggle
            testID={group().toggleTestId ?? `achievement-group-toggle-${group().id}`}
            label={group().toggleLabel ?? ""}
            checked={
              group().checked === "true"
                ? true
                : group().checked === "mixed"
                  ? "mixed"
                  : false
            }
            onPress={() =>
              props.onToggle(group().toggleIds ?? [], group().toggleCompleted ?? !group().allCompleted)
            }
          />
          <If when={group().hidden}>
            <PillBadge label="隐藏" tone="highlight" />
          </If>
        </View>
        <View style={{ width: "100%", minWidth: 0, paddingLeft: SPACE_3, gap: SPACE_1 }}>
          <Each of={group().rows} key={(row) => row.id}>
            {(row, index) => (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                <If when={index() > 0}>
                  <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />
                </If>
                <AchievementRow row={() => row()} onToggle={props.onToggle} onOpenDetail={props.onOpenDetail} />
              </View>
            )}
          </Each>
        </View>
      </View>
    </If>
  );
}

function CollectionButton(props: {
  item: () => AchievementCollectionItem;
  onSelect: () => void;
}) {
  const item = () => props.item();
  return (
    <BaseButton
      testID={item().testId}
      role="button"
      selected={item().selected}
      accessibilityLabel={item().label}
      accessibilityState={{ selected: item().selected }}
      onPress={props.onSelect}
      style={{
        width: "100%",
        minWidth: 0,
        paddingHorizontal: SPACE_3,
        paddingVertical: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: item().selected ? p().navActiveBg : "transparent",
        transitionProperty: "background-color",
        transitionDuration: motionMs(120),
      }}
      hoverStyle={{ backgroundColor: p().navActiveBg }}
      activeStyle={{ backgroundColor: p().buttonPressBg }}
      focusVisibleStyle={focusRing()}
    >
      <Text
        style={{
          fontSize: BODY,
          fontWeight: item().selected ? "600" : "400",
          color: item().selected ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
          minWidth: 0,
        }}
      >
        {item().label}
      </Text>
    </BaseButton>
  );
}

function CollectionPager(props: {
  collection: () => AchievementCollectionsProjection | undefined;
  onPage: (page: number) => void;
}) {
  const collection = () => props.collection();
  const page = () => collection()?.page ?? 0;
  const pages = () => collection()?.pageCount ?? 1;
  return (
    <If when={pages() > 1}>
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
        <If when={page() > 0}>
          <Button
            testID={collection()?.prevTestId ?? "achievement-collection-prev"}
            label="上一页合辑"
            variant="secondary"
            onPress={() => props.onPage(Math.max(0, page() - 1))}
            style={{ minHeight: 28, paddingHorizontal: SPACE_2, paddingVertical: SPACE_1 }}
          />
        </If>
        <Text
          testID={collection()?.statusTestId ?? "achievement-collection-page-status"}
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {collection()?.status ?? ""}
        </Text>
        <If when={page() + 1 < pages()}>
          <Button
            testID={collection()?.nextTestId ?? "achievement-collection-next"}
            label="下一页合辑"
            variant="secondary"
            onPress={() => props.onPage(page() + 1)}
            style={{ minHeight: 28, paddingHorizontal: SPACE_2, paddingVertical: SPACE_1 }}
          />
        </If>
      </View>
    </If>
  );
}

function CollectionSidebar(props: {
  collection: () => AchievementCollectionsProjection | undefined;
  onSelect: (category: "all" | "outside" | number) => void;
  onPage: (page: number) => void;
}) {
  const collection = () => props.collection();
  return (
    <Card
      testID="achievement-collection-sidebar"
      style={{
        width: 268,
        flexShrink: 0,
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
        overflow: "hidden",
      }}
    >
      <CardHeading>成就合辑</CardHeading>
      <If when={collection()?.all}>
        {(all) => (
          <CollectionButton
            item={() => collection()?.all ?? all()}
            onSelect={() => props.onSelect("all")}
          />
        )}
      </If>
      <CollectionPager collection={collection} onPage={props.onPage} />
      <Scroll style={{ width: "100%", minWidth: 0, maxHeight: 520 }}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
          <Each of={collection()?.items ?? []} key={(item) => item.key}>
            {(item) => (
              <CollectionButton
                item={() => item()}
                onSelect={() =>
                  props.onSelect(
                    item().key === "all"
                      ? "all"
                      : item().key === "outside"
                        ? "outside"
                        : Number(item().key),
                  )
                }
              />
            )}
          </Each>
        </View>
      </Scroll>
      <If when={collection()?.outside}>
        {(outside) => (
          <CollectionButton
            item={() => collection()?.outside ?? outside()}
            onSelect={() => props.onSelect("outside")}
          />
        )}
      </If>
    </Card>
  );
}

function CollectionSwitch(props: {
  deciding: () => AchievementBrowseResponse | null;
  collection: () => AchievementCollectionsProjection | undefined;
  open: boolean;
  onToggle: () => void;
  onSelect: (category: "all" | "outside" | number) => void;
  onPage: (page: number) => void;
}) {
  const collection = () => props.collection();
  return (
    <Card
      testID="achievement-collection-switch"
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_3,
        gap: SPACE_2,
        alignItems: "stretch",
      }}
    >
      <BaseButton
        testID="achievement-collection-switch-toggle"
        role="button"
        accessibilityLabel="切换合集"
        expanded={props.open}
        accessibilityState={{ expanded: props.open }}
        onPress={props.onToggle}
        style={{
          width: "100%",
          minWidth: 0,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().card,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
        hoverStyle={{ backgroundColor: p().buttonHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text style={{ fontSize: CONTROL, color: p().ink, minWidth: 0 }}>
          {`当前合辑 · ${props.deciding()?.overview?.categoryName ?? ""}`}
        </Text>
        <Icon markup={ICON_CHEVRON_DOWN} color={p().mutedInk} size={16} />
      </BaseButton>
      <If when={props.open}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <CollectionPager collection={collection} onPage={props.onPage} />
          <Scroll style={{ width: "100%", minWidth: 0, maxHeight: 240 }}>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                gap: SPACE_1,
              }}
            >
              <If when={collection()?.all}>
                {(all) => (
                  <CollectionButton
                    item={() => collection()?.all ?? all()}
                    onSelect={() => props.onSelect("all")}
                  />
                )}
              </If>
              <Each of={collection()?.items ?? []} key={(item) => item.key}>
                {(item) => (
                  <CollectionButton
                    item={() => item()}
                    onSelect={() =>
                      props.onSelect(
                        item().key === "all"
                          ? "all"
                          : item().key === "outside"
                            ? "outside"
                            : Number(item().key),
                      )
                    }
                  />
                )}
              </Each>
              <If when={collection()?.outside}>
                {(outside) => (
                  <CollectionButton
                    item={() => collection()?.outside ?? outside()}
                    onSelect={() => props.onSelect("outside")}
                  />
                )}
              </If>
            </View>
          </Scroll>
        </View>
      </If>
    </Card>
  );
}

function OperationBar(props: {
  uid: () => string | null;
  hasRecords: boolean;
  path: () => string;
  onPathChange: (value: string) => void;
  onPick: () => void;
  onImport: () => void;
  importButtonRef?: (node: ViewRef | null) => void;
  onSpec: () => void;
  onExport: () => void;
  importMessage: () => AchievementNotice | null;
  operationNotice: () => NoticeRecord | null;
  progressMessage: () => AchievementNotice | null;
}) {
  return (
    <>
      <Card
        testID="achievement-operation-bar"
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_4,
          gap: SPACE_3,
          alignItems: "stretch",
        }}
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
          <Text
            style={{
              fontSize: CONTROL,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.uid()
              ? `当前游戏 UID：${props.uid() ?? ""}`
              : "尚未选择游戏 UID"}
          </Text>
          <View
            style={{
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <Button
              testID="achievement-uiaf-spec"
              label="UIAF 规范"
              variant="secondary"
              onPress={props.onSpec}
            />
            <Button
              testID="achievement-uiaf-export"
              label="导出 UIAF"
              variant="secondary"
              onPress={props.onExport}
            />
          </View>
        </View>
        <View
          testID="achievement-import-group"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <View
            testID="achievement-uiaf-path"
            style={{
              flex: 1,
              minWidth: 180,
              maxWidth: 520,
            }}
          >
            <Input
              testID="uiaf-file"
              accessibilityLabel="UIAF 文件路径"
              placeholder="UIAF 文件路径"
              value={props.path()}
              onChange={({ value }) => props.onPathChange(value)}
              style={{
                width: "100%",
                height: 36,
                minWidth: 0,
                paddingHorizontal: SPACE_3,
                borderRadius: RADIUS_CONTROL,
                borderWidth: 1,
                borderColor: p().border,
                backgroundColor: p().card,
                fontSize: CONTROL,
                color: p().ink,
                placeholderColor: p().mutedInk,
                caretColor: p().ink,
              }}
              focusVisibleStyle={focusRing()}
            />
          </View>
          <Button
            testID="achievement-uiaf-pick"
            label="选择文件…"
            variant="secondary"
            onPress={props.onPick}
          />
          <Button
            testID="achievement-uiaf-import"
            label="导入 UIAF"
            variant={props.hasRecords ? "primary" : "secondary"}
            controlRef={props.importButtonRef}
            onPress={props.onImport}
          />
        </View>
      </Card>

      <If when={props.importMessage() != null}>
        <View testID="achievement-import-message" style={{ width: "100%", minWidth: 0 }}>
          <AlertBanner
            tone={toneForNotice(props.importMessage()?.tone ?? "danger")}
            message={props.importMessage()?.message ?? ""}
          />
        </View>
      </If>
      <If
        when={
          props.operationNotice() != null &&
          (props.operationNotice()?.uid === (props.uid() ?? "") ||
            props.operationNotice()?.uid === "")
        }
      >
        <View testID="achievement-operation-message" style={{ width: "100%", minWidth: 0 }}>
          <AlertBanner
            tone={toneForNotice(props.operationNotice()?.notice.tone ?? "danger")}
            message={props.operationNotice()?.notice.message ?? ""}
          />
        </View>
      </If>
      <If when={props.progressMessage() != null}>
        <View testID="achievement-progress-message" style={{ width: "100%", minWidth: 0 }}>
          <AlertBanner
            tone={toneForNotice(props.progressMessage()?.tone ?? "danger")}
            message={props.progressMessage()?.message ?? ""}
          />
        </View>
      </If>
    </>
  );
}

function UiafDialog(props: {
  pending: () => PendingChoice | null;
  restoreFocus: () => void;
  onCancel: () => void;
  onImport: (token: number, uid: string) => void;
  onOpenAccount: () => void;
}) {
  const pending = () => props.pending();
  return (
    <ModalDialog
      open={pending() != null}
      title="导入 UIAF"
      testID="uiaf-import-dialog"
      cardTestID="uiaf-import-card"
      cancelTestID="uiaf-import-cancel"
      cancelLabel="取消"
      restoreFocus={props.restoreFocus}
      onCancel={props.onCancel}
    >
      <If when={pending()}>
        {(current) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Text style={{ fontSize: BODY, color: p().ink }}>
              {`已读取 ${current().recordCount} 项成就`}
            </Text>
            <If when={current().declaredMissing}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                {`文件声明的 UID 为 ${current().declaredUid ?? ""}，请先在账号管理中创建该数据空间`}
              </Text>
            </If>
            <If when={current().declaredUid == null && current().uids.length === 0}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                文件未声明 UID，请先在账号管理中创建 UID 数据空间
              </Text>
            </If>
            <If when={current().declaredUid == null && current().uids.length > 0}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                文件未声明 UID，请选择导入目标
              </Text>
            </If>
            <If when={current().previews.length > 0}>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <Each of={current().previews} key={(preview) => preview.uid}>
                  {(preview) => (
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1, alignItems: "flex-start" }}>
                      <Button
                        testID={`achievement-import-target-${preview().uid}`}
                        label={`导入至 UID ${preview().uid}`}
                        variant="secondary"
                        onPress={() => props.onImport(current().token, preview().uid)}
                      />
                      <If when={preview().summary != null}>
                        <Text
                          style={{
                            fontSize: META,
                            color: p().mutedInk,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {`${preview().summary ?? ""} · ${preview().overlap ?? ""}`}
                        </Text>
                      </If>
                      <If when={preview().error != null}>
                        <Text style={{ fontSize: META, color: p().dangerInk }}>
                          {preview().error ?? ""}
                        </Text>
                      </If>
                    </View>
                  )}
                </Each>
              </View>
            </If>
            <If when={current().declaredMissing || (current().declaredUid == null && current().uids.length === 0)}>
              <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                <Button
                  testID="uiaf-import-open-account"
                  label="前往账号管理"
                  variant="secondary"
                  onPress={props.onOpenAccount}
                />
              </View>
            </If>
          </View>
        )}
      </If>
    </ModalDialog>
  );
}

export function AchievementsPage(props: AchievementsPageProps) {
  const width = signal(1040);
  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const query = linkedSignal(() => {
    props.uid();
    return "";
  });
  const filters = linkedSignal<FilterState>(() => {
    props.uid();
    return { category: "all", version: null, completed: null, hiddenOnly: false };
  });
  const page = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const collectionPage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const selectorPage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const selectorOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const versionOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const revision = signal(0);
  const importPath = signal("");
  const importMessage = signal<AchievementNotice | null>(null);
  const operationNotice = signal<NoticeRecord | null>(null);
  const progressMessage = signal<AchievementNotice | null>(null);
  const pendingChoice = signal<PendingChoice | null>(null);
  const pendingBatch = signal<{
    name: string;
    completed: boolean;
    targets: number[];
  } | null>(null);
  let importButton: ViewRef | null = null;
  let batchTrigger: ViewRef | null = null;

  const data = computed<AchievementBrowseResponse | null>(() => {
    props.active();
    props.uid();
    revision();
    return browseAchievements({
      query: query(),
      filters: filters(),
      page: page(),
      pageSize: PAGE_SIZE,
      collectionPage: collectionPage(),
      selectorPage: selectorPage(),
    });
  });

  const resetPaging = () => {
    page.set(0);
    collectionPage.set(0);
    selectorPage.set(0);
  };

  const changeFilter = (update: (current: FilterState) => FilterState) => {
    filters.update((current) => update(current));
    resetPaging();
    selectorOpen.set(false);
    versionOpen.set(false);
  };

  const selectCategory = (category: "all" | "outside" | number) => {
    changeFilter((current) => ({ ...current, category }));
  };

  const applyToggle = (ids: number[], completed: boolean) => {
    toggleAchievements(ids.map((id) => ({ id, completed })))
      .then((response) => {
        if (!response.ok) {
          progressMessage.set(response.message ?? null);
          return;
        }
        progressMessage.set(null);
        revision.update((value) => value + 1);
      })
      .catch(() => {});
  };

  const applyImport = (token: number, uid: string) => {
    commitAchievementsImport(token, uid)
      .then((response) => {
        pendingChoice.set(null);
        if (response.message) {
          importMessage.set(response.message);
        }
        if (response.ok && response.changed) {
          revision.update((value) => value + 1);
        }
      })
      .catch(() => {
        pendingChoice.set(null);
      });
  };

  const loadFile = (path: string) => {
    importMessage.set(null);
    const response = readAchievementsImport(path);
    if (!response.ok || response.token == null) {
      importMessage.set(response.message ?? null);
      return;
    }
    const token = response.token;
    if (response.autoTarget) {
      applyImport(token, response.autoTarget);
      return;
    }
    const uids = response.uids ?? [];
    const declaredUid = response.uid ?? null;
    const declaredMissing = response.declaredMissing ?? false;
    const previews = declaredMissing
      ? []
      : uids.map((uid) => {
          const preview = previewAchievementsImport(token, uid);
          return {
            uid,
            summary: preview.summary,
            overlap: preview.overlap,
            error: preview.ok ? undefined : preview.message?.message,
          };
        });
    pendingChoice.set({
      token,
      declaredUid,
      recordCount: response.recordCount ?? 0,
      uids,
      declaredMissing,
      previews,
    });
  };

  const pickFile = () => {
    pickAchievementsFile()
      .then((response) => {
        if (response.error) {
          importMessage.set({ tone: "danger", message: response.error });
          return;
        }
        if (!response.path) return;
        importPath.set(response.path);
        loadFile(response.path);
      })
      .catch(() => {});
  };

  const triggerImport = () => {
    const path = importPath().trim().replace(/^"+|"+$/g, "");
    if (!path) {
      importMessage.set({ tone: "warning", message: "请先选择 UIAF 文件" });
      return;
    }
    loadFile(path);
  };

  const cancelChoice = () => {
    cancelAchievementsImport();
    pendingChoice.set(null);
  };

  const exportUiaf = () => {
    const uid = data()?.uid;
    if (!uid) {
      operationNotice.set({
        uid: "",
        notice: { tone: "danger", message: "请先选择游戏 UID" },
      });
      return;
    }
    const response = exportAchievementsUiaf(uid);
    if (response.message) {
      operationNotice.set({ uid, notice: response.message });
    }
  };

  const copySpec = () => {
    openUiafSpec()
      .then((response) => {
        if (!response.ok && response.message) importMessage.set(response.message);
      })
      .catch(() => {});
  };

  const openDetail = (link: LinkRef) => {
    openEncyclopediaDetail(
      { category: link.category, slug: link.slug },
      { origin: "achievements", trailName: link.trailName ?? link.name },
    );
  };

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const currentFilter = () => filters();
  const currentData = () => data();
  const currentOverview = () => data()?.overview;
  const currentFilters = () => data()?.filters;
  const currentPage = () => data()?.page;
  const currentCollections = () => data()?.collections;
  const currentSelector = () => data()?.selector;
  const currentBatch = () => data()?.batch ?? null;
  const currentUid = () => data()?.uid ?? null;

  return (
    <>
      <Scroll testID="launcher-achievements-scroll" style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
        <View
          onLayout={(event) => {
            const measured = event.bounds.size.width;
            if (measured > 0 && Math.abs(measured - width()) > 0.5) {
              width.set(measured);
            }
          }}
          style={{ width: "100%", minWidth: 0, alignItems: "center" }}
        >
          <View
            testID="launcher-page-shell"
            style={{
              width: "100%",
              maxWidth: CONTENT_WIDE_MAX_WIDTH,
              minWidth: 0,
              padding: shellPadding(),
              gap: SPACE_3,
            }}
          >
            <View
              testID="launcher-page-title"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "flex-start",
                gap: SPACE_3,
              }}
            >
              <View style={{ flex: 1, minWidth: 0 }}>
                <Text style={{ fontSize: PAGE_TITLE, color: p().ink }}>成就管理</Text>
              </View>
            </View>

            <If when={currentData() != null}>
              <OperationBar
                uid={currentUid}
                hasRecords={currentData()?.hasRecords === true}
                path={importPath}
                onPathChange={(value) => {
                  importPath.set(value);
                  importMessage.set(null);
                  if (pendingChoice() != null) cancelChoice();
                }}
                onPick={pickFile}
                onImport={triggerImport}
                importButtonRef={(node) => {
                  importButton = node;
                }}
                onSpec={copySpec}
                onExport={exportUiaf}
                importMessage={importMessage}
                operationNotice={operationNotice}
                progressMessage={progressMessage}
              />
            </If>

            <If when={currentData()?.available === false}>
                      <If
                        when={currentData()?.warning != null}
                        else={
                          <AlertBanner
                            tone="danger"
                            message={currentData()?.error ?? "无法读取成就数据"}
                          />
                        }
                      >
                        <AlertBanner tone="warning" message={currentData()?.warning ?? ""} />
                      </If>
            </If>

            <If when={currentData()?.available === true && currentData()?.uid == null}>
                  <EmptyState
                    testID="achievements-empty-state"
                    title="请在账号管理中创建或选择游戏 UID"
                    message="选择游戏 UID 后，才能查看并记录该 UID 的成就进度。"
                    action={
                      <Button
                        testID="achievements-empty-cta"
                        label="前往账号管理"
                        variant="primary"
                        onPress={props.onOpenAccount}
                      />
                    }
                  />
            </If>

            <If when={currentData()?.available === true && currentData()?.uid != null}>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                          <View
                            testID="achievement-heading"
                            style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
                          >
                            <Text
                              style={{
                                fontSize: CARD_HEADING,
                                fontWeight: "600",
                                color: p().ink,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {currentData()?.heading?.title ?? ""}
                            </Text>
                            <Text
                              style={{
                                fontSize: META,
                                color: p().mutedInk,
                                fontVariant: ["tabular-nums"],
                              }}
                            >
                              {currentData()?.heading?.catalogText ?? ""}
                            </Text>
                          </View>
                          <If when={currentData()?.hasRecords === false}>
                            <EmptyState
                              testID="achievements-no-records-empty"
                              title="暂无成就进度"
                              message="下一步：点击成就右侧勾选框标记完成，或选择一个已有的 UIAF 文件导入进度。"
                              action={
                                <Button
                                  testID="achievements-no-records-cta"
                                  label="选择 UIAF 文件"
                                  variant="primary"
                                  onPress={pickFile}
                                />
                              }
                            />
                          </If>
                          <View
                            testID="achievement-workspace"
                            style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
                          >
                            <If when={narrow()}>
                              <CollectionSwitch
                                deciding={currentData}
                                collection={currentSelector}
                                open={selectorOpen()}
                                onToggle={() => selectorOpen.update((open) => !open)}
                                onSelect={selectCategory}
                                onPage={(next) => selectorPage.set(next)}
                              />
                            </If>
                            <View
                              style={{
                                width: "100%",
                                minWidth: 0,
                                flexDirection: narrow() ? "column" : "row",
                                alignItems: "flex-start",
                                gap: SPACE_3,
                              }}
                            >
                              <If when={!narrow()}>
                                <CollectionSidebar
                                  collection={currentCollections}
                                  onSelect={selectCategory}
                                  onPage={(next) => collectionPage.set(next)}
                                />
                              </If>
                              <View style={{ flex: 1, width: narrow() ? "100%" : undefined, minWidth: 0, gap: SPACE_3 }}>
                                <Card
                                  testID="achievement-overview"
                                  style={{
                                    width: "100%",
                                    minWidth: 0,
                                    padding: SPACE_4,
                                    gap: SPACE_2,
                                    alignItems: "stretch",
                                  }}
                                >
                                  <View
                                    style={{
                                      width: "100%",
                                      minWidth: 0,
                                      flexDirection: "row",
                                      alignItems: "center",
                                      gap: SPACE_3,
                                    }}
                                  >
                                    <Icon markup={ICON_TROPHY} color={p().mutedInk} size={24} />
                                    <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                                      <Text
                                        style={{
                                          fontSize: CARD_HEADING,
                                          fontWeight: "600",
                                          color: p().ink,
                                          minWidth: 0,
                                        }}
                                      >
                                        {currentOverview()?.categoryName ?? ""}
                                      </Text>
                                      <Text
                                        style={{
                                          fontSize: CONTROL,
                                          color: p().ink,
                                          fontVariant: ["tabular-nums"],
                                        }}
                                      >
                                        {`已完成 ${currentOverview()?.completed ?? 0}/${currentOverview()?.total ?? 0} · ${currentOverview()?.percent ?? 0}%`}
                                      </Text>
                                    </View>
                                  </View>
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
                                    <PillBadge
                                      label={`原石 ${currentOverview()?.earnedReward ?? 0}/${currentOverview()?.totalReward ?? 0}`}
                                      tone="info"
                                    />
                                    <PillBadge
                                      label={`隐藏成就 ${currentOverview()?.hiddenCompleted ?? 0}/${currentOverview()?.hiddenTotal ?? 0}`}
                                      tone="highlight"
                                    />
                                  </View>
                                  <ProgressBar
                                    testID="achievement-progress"
                                    label="成就完成进度"
                                    value={
                                      (currentOverview()?.total ?? 0) > 0
                                        ? (currentOverview()?.completed ?? 0) / (currentOverview()?.total ?? 1)
                                        : 0
                                    }
                                  />
                                  <ProgressBar
                                    testID="achievement-hidden-progress"
                                    label="隐藏成就完成进度"
                                    value={
                                      (currentOverview()?.hiddenTotal ?? 0) > 0
                                        ? (currentOverview()?.hiddenCompleted ?? 0) /
                                          (currentOverview()?.hiddenTotal ?? 1)
                                        : 0
                                    }
                                  />
                                </Card>

                                <Card
                                  testID="achievement-filter-card"
                                  style={{
                                    width: "100%",
                                    minWidth: 0,
                                    padding: SPACE_3,
                                    gap: SPACE_2,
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
                                      <Button
                                        testID="achievement-status-all"
                                        label={`全部 (${currentFilters()?.counts.total ?? 0})`}
                                        variant="secondary"
                                        selected={currentFilters()?.selected === "all"}
                                        onPress={() =>
                                          changeFilter((current) => ({ ...current, completed: null }))
                                        }
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                          backgroundColor:
                                            currentFilters()?.selected === "all"
                                              ? p().navActiveBg
                                              : p().card,
                                        }}
                                      />
                                      <Button
                                        testID="achievement-status-incomplete"
                                        label={`未完成 (${currentFilters()?.counts.incomplete ?? 0})`}
                                        variant="secondary"
                                        selected={currentFilters()?.selected === "incomplete"}
                                        onPress={() =>
                                          changeFilter((current) => ({ ...current, completed: false }))
                                        }
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                          backgroundColor:
                                            currentFilters()?.selected === "incomplete"
                                              ? p().navActiveBg
                                              : p().card,
                                        }}
                                      />
                                      <Button
                                        testID="achievement-status-complete"
                                        label={`已完成 (${currentFilters()?.counts.completed ?? 0})`}
                                        variant="secondary"
                                        selected={currentFilters()?.selected === "complete"}
                                        onPress={() =>
                                          changeFilter((current) => ({ ...current, completed: true }))
                                        }
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                          backgroundColor:
                                            currentFilters()?.selected === "complete"
                                              ? p().navActiveBg
                                              : p().card,
                                        }}
                                      />
                                      <Button
                                        testID="achievement-hide-filter"
                                        label="仅隐藏成就"
                                        variant="secondary"
                                        selected={currentFilters()?.hiddenOnly ?? false}
                                        onPress={() =>
                                          changeFilter((current) => ({
                                            ...current,
                                            hiddenOnly: !current.hiddenOnly,
                                          }))
                                        }
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                          backgroundColor: currentFilters()?.hiddenOnly
                                            ? p().navActiveBg
                                            : p().card,
                                        }}
                                      />
                                      <Button
                                        testID="achievement-version-toggle"
                                        label={`版本：${currentFilters()?.versionLabel ?? "全部版本"}`}
                                        variant="secondary"
                                        expanded={versionOpen()}
                                        onPress={() => versionOpen.update((open) => !open)}
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                        }}
                                      />
                                    </View>
                                    <If when={currentBatch()}>
                                      {(batch) => (
                                        <Button
                                          testID={batch().toggleTestId}
                                          label={batch().label}
                                          variant="secondary"
                                          controlRef={(node) => {
                                            batchTrigger = node;
                                          }}
                                          onPress={() => pendingBatch.set(currentBatch())}
                                          style={{
                                            minHeight: 28,
                                            paddingHorizontal: SPACE_2,
                                            paddingVertical: SPACE_1,
                                          }}
                                        />
                                      )}
                                    </If>
                                  </View>

                                  <Input
                                    testID="achievement-search"
                                    accessibilityLabel="搜索成就名称或描述"
                                    placeholder="搜索成就名称或描述"
                                    value={query()}
                                    onChange={({ value }) => {
                                      query.set(value);
                                      resetPaging();
                                    }}
                                    style={{
                                      width: "100%",
                                      maxWidth: 320,
                                      height: 36,
                                      minWidth: 0,
                                      paddingHorizontal: SPACE_3,
                                      borderRadius: RADIUS_CONTROL,
                                      borderWidth: 1,
                                      borderColor: p().border,
                                      backgroundColor: p().card,
                                      fontSize: CONTROL,
                                      color: p().ink,
                                      placeholderColor: p().mutedInk,
                                      caretColor: p().ink,
                                    }}
                                    focusVisibleStyle={focusRing()}
                                  />

                                  <If when={versionOpen()}>
                                    <View
                                      testID="achievement-version-menu"
                                      style={{
                                        width: "100%",
                                        minWidth: 0,
                                        flexDirection: "row",
                                        flexWrap: "wrap",
                                        alignItems: "center",
                                        gap: SPACE_2,
                                      }}
                                    >
                                      <Button
                                        testID="achievement-version-all"
                                        label="全部版本"
                                        variant="secondary"
                                        selected={currentFilter().version == null}
                                        onPress={() =>
                                          changeFilter((current) => ({ ...current, version: null }))
                                        }
                                        style={{
                                          minHeight: 28,
                                          paddingHorizontal: SPACE_2,
                                          paddingVertical: SPACE_1,
                                        }}
                                      />
                                      <Each
                                        of={currentFilters()?.versions ?? []}
                                        key={(version) => version.value}
                                      >
                                        {(version) => (
                                          <Button
                                            testID={`achievement-version-${version().value}`}
                                            label={version().label}
                                            variant="secondary"
                                            selected={currentFilter().version === version().value}
                                            onPress={() =>
                                              changeFilter((current) => ({
                                                ...current,
                                                version: version().value,
                                              }))
                                            }
                                            style={{
                                              minHeight: 28,
                                              paddingHorizontal: SPACE_2,
                                              paddingVertical: SPACE_1,
                                            }}
                                          />
                                        )}
                                      </Each>
                                    </View>
                                  </If>
                                </Card>

                                <Card
                                  testID="achievement-list-card"
                                  style={{
                                    width: "100%",
                                    minWidth: 0,
                                    padding: SPACE_3,
                                    gap: SPACE_2,
                                    alignItems: "stretch",
                                  }}
                                >
                                  <If
                                    when={currentPage()?.hasGroups ?? false}
                                    else={
                                      <Text style={{ fontSize: CONTROL, color: p().ink }}>
                                        未找到匹配的成就
                                      </Text>
                                    }
                                  >
                                    <Text
                                      testID={currentPage()?.statusTestId ?? "achievement-page-status"}
                                      style={{
                                        fontSize: META,
                                        color: p().mutedInk,
                                        fontVariant: ["tabular-nums"],
                                      }}
                                    >
                                      {currentPage()?.status ?? ""}
                                    </Text>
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
                                      <If when={currentPage()?.hasPrev ?? false}>
                                        <Button
                                          testID={currentPage()?.prevTestId ?? "achievement-page-prev"}
                                          label="上一页"
                                          variant="secondary"
                                          onPress={() => page.set(Math.max(0, (currentPage()?.page ?? 1) - 1))}
                                          style={{
                                            minHeight: 28,
                                            paddingHorizontal: SPACE_2,
                                            paddingVertical: SPACE_1,
                                          }}
                                        />
                                      </If>
                                      <If when={currentPage()?.hasNext ?? false}>
                                        <Button
                                          testID={currentPage()?.nextTestId ?? "achievement-page-next"}
                                          label="下一页"
                                          variant="secondary"
                                          onPress={() => page.set((currentPage()?.page ?? 0) + 1)}
                                          style={{
                                            minHeight: 28,
                                            paddingHorizontal: SPACE_2,
                                            paddingVertical: SPACE_1,
                                          }}
                                        />
                                      </If>
                                    </View>
                                    <Each of={currentData()?.groups ?? []} key={(group) => group.id}>
                                      {(group) => (
                                        <AchievementGroup
                                          group={() => group()}
                                          onToggle={applyToggle}
                                          onOpenDetail={openDetail}
                                        />
                                      )}
                                    </Each>
                                  </If>
                                </Card>
                              </View>
                            </View>
                          </View>
              </View>
            </If>
          </View>
        </View>
      </Scroll>

      <If when={pendingChoice() != null}>
        <UiafDialog
          pending={pendingChoice}
          restoreFocus={() => importButton?.focus()}
          onCancel={cancelChoice}
          onImport={applyImport}
          onOpenAccount={() => {
            cancelChoice();
            props.onOpenAccount();
          }}
        />
      </If>

      <ConfirmDialog
        open={pendingBatch() != null}
        testID="achievement-batch-dialog"
        cancelTestID="achievement-batch-cancel"
        confirmTestID="achievement-batch-confirm"
        title={`${pendingBatch()?.completed ? "全选本合辑" : "取消全选本合辑"}？`}
        description={
          pendingBatch()
            ? `UID ${currentUid() ?? ""} · 合辑「${pendingBatch()?.name ?? ""}」将变更 ${pendingBatch()?.targets.length ?? 0} 项成就。${
                pendingBatch()?.completed
                  ? "已完成项的进度数值与完成时间会保留。"
                  : "进度数值会保留，完成时间与来源将清除。"
              }`
            : ""
        }
        confirmLabel={pendingBatch()?.completed ? "全选本合辑" : "取消全选本合辑"}
        cancelLabel="取消"
        destructive={pendingBatch()?.completed === false}
        restoreFocus={() => batchTrigger?.focus()}
        onCancel={() => pendingBatch.set(null)}
        onConfirm={() => {
          const pending = pendingBatch();
          pendingBatch.set(null);
          if (pending) applyToggle(pending.targets, pending.completed);
        }}
      />
    </>
  );
}
