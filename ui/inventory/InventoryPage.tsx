//! TSX inventory warehouse page: snapshot history, category browsing, search,
//! sorting, paged item cards, snapshot import and authorized material sync.

import {
  Scroll,
  Text,
  View,
  computed,
  effect,
  linkedSignal,
  reduceMotion,
  signal,
} from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  CompactField,
  DisclosureSection,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  LoadingNote,
  NoticeBanner,
  PageHeader,
  PageToolbar,
  Pagination,
  PillBadge,
  QuietLink,
  RarityBadge,
  RarityIcon,
  SegmentedControl,
  SelectControl,
  SwitchRow,
  TextInput,
  focusRing,
} from "../design/components";
import { noticeTone } from "../design/components/internal";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
  ICON_GEM,
  ICON_PACKAGE,
  ICON_SWORD,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  LABEL_SPINE,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_ONE_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { LinkRef } from "../encyclopedia/types";
import { notify } from "../shell/notifications";
import {
  browseInventory,
  cancelInventoryImport,
  cancelInventorySync,
  commitInventoryImport,
  exportInventorySnapshot,
  loadInventoryEnhance,
  loadInventoryIcon,
  loadInventoryTriage,
  pickInventoryFile,
  previewInventoryImport,
  readInventoryImport,
  saveInventoryTriageSettings,
  syncInventoryMaterials,
} from "./bridge";
import type {
  InventoryArtifactAnalysisResponse,
  InventoryArtifactViewKey,
  InventoryBrowseResponse,
  InventoryCategoryKey,
  InventoryEnhanceResponse,
  InventoryEnhanceRow,
  InventoryIconRequest,
  InventoryImportMetadata,
  InventoryImportPreviewResponse,
  InventoryNotice,
  InventoryRow,
  InventoryTriageRow,
  InventoryTriageSettings,
} from "./types";

export interface InventoryPageProps {
  active: () => boolean;
  uid: () => string | null;
  onOpenAccount: () => void;
}

interface PendingImportState {
  metadata: InventoryImportMetadata;
  timestamp: string;
  omittedConfirmed: boolean;
  preview: InventoryImportPreviewResponse | null;
}

interface SyncOutcome {
  uid: string;
  notice: InventoryNotice;
}

const PAGE_SIZE = 30;
const CATEGORY_OPTIONS = [
  { value: "weapons", label: "武器" },
  { value: "artifacts", label: "圣遗物" },
  { value: "materials", label: "材料" },
] as const;
const ARTIFACT_VIEW_OPTIONS = [
  { value: "all", label: "全部圣遗物" },
  { value: "triage", label: "整理清单" },
  { value: "filters", label: "刷本规则" },
  { value: "enhance", label: "强化推荐" },
] as const;

function motionMs(ms: number): number {
  return reduceMotion() ? 0 : ms;
}

function kindIcon(kind: string): string {
  switch (kind) {
    case "weapon":
      return ICON_SWORD;
    case "artifact":
      return ICON_GEM;
    default:
      return ICON_PACKAGE;
  }
}

/** Fixed-size official item image with a rarity-tinted shared placeholder. */
function ItemIcon(props: {
  icon: InventoryIconRequest | null;
  testId: string;
  kind: string;
  rarity: number;
  accessibilityLabel?: string;
}) {
  const cached = signal<string | null>(null);
  effect(() => {
    const icon = props.icon;
    if (!icon) return;
    let active = true;
    loadInventoryIcon(icon)
      .then((path) => {
        if (active && path) cached.set(path);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });
  return (
    <RarityIcon
      rarity={props.rarity}
      size={40}
      src={cached()}
      placeholder={kindIcon(props.kind)}
      testID={props.testId}
      imageTestID={`${props.testId}-image`}
      placeholderTestID={`${props.testId}-placeholder`}
      accessibilityLabel={props.accessibilityLabel}
    />
  );
}

function StatusField(props: { label: string; value: string; relative?: string | null }) {
  return (
    <View
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_1,
        minWidth: 0,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        style={{
          fontSize: BODY,
          fontWeight: "500",
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
      {props.relative ? (
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.relative}
        </Text>
      ) : null}
    </View>
  );
}

function ItemCard(props: {
  row: InventoryRow;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  return (
    <Card
      testID={row().cardTestId}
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
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind={row().kind}
          rarity={row().rarity}
          accessibilityLabel={`${row().name}${row().rarity > 0 ? ` · ${row().rarity} 星` : ""}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink, minWidth: 0 }}>
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: p().bodyInk,
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <PageToolbar>
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {`${row().tag} · ${row().typeLabel}`}
        </Text>
        <If when={row().rarity > 0}>
          <RarityBadge rarity={row().rarity} />
        </If>
      </PageToolbar>
      <View testID={row().detailTestId} style={{ width: "100%", minWidth: 0 }}>
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {row().detail}
        </Text>
      </View>
      <If when={row().artifact}>
        {(detail) => (
          <View
            testID={`${row().cardTestId}-detail`}
            style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
          >
            <If when={detail().initialLabel !== null}>
              <Text
                testID={`${row().cardTestId}-initial`}
                style={{
                  fontSize: META,
                  fontWeight: "500",
                  color: p().bodyInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {detail().initialLabel ?? ""}
              </Text>
            </If>
            <If when={detail().substats.length > 0}>
              <View
                testID={`${row().cardTestId}-substats`}
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  columnGap: SPACE_2,
                  rowGap: SPACE_1,
                }}
              >
                <Each of={detail().substats} key={(stat) => stat.key}>
                  {(stat) => (
                    <Text
                      style={{
                        fontSize: META,
                        color: p().bodyInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {stat().text}
                    </Text>
                  )}
                </Each>
              </View>
            </If>
            <If when={detail().unactivated.length > 0}>
              <View
                testID={`${row().cardTestId}-unactivated`}
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  columnGap: SPACE_2,
                  rowGap: SPACE_1,
                }}
              >
                <Each of={detail().unactivated} key={(stat) => stat.key}>
                  {(stat) => (
                    <Text
                      style={{
                        fontSize: META,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {stat().text}
                    </Text>
                  )}
                </Each>
              </View>
            </If>
          </View>
        )}
      </If>
      <If
        when={row().link}
        else={
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {row().missingText ?? "暂无对应资料"}
          </Text>
        }
      >
        {(link) => (
          <QuietLink
            testID={link().testId}
            label="查看资料"
            onPress={() => props.onOpenDetail(link())}
          />
        )}
      </If>
    </Card>
  );
}

function InventoryImportPanel(props: {
  path: string;
  onPathChange: (value: string) => void;
  pending: PendingImportState | null;
  message: InventoryNotice | null;
  onPick: () => void;
  onRead: () => void;
  onTimestampChange: (value: string) => void;
  onToggleOmitted: () => void;
  onPreview: (uid: string) => void;
  onCommit: () => void;
  onCancel: () => void;
  onOpenAccount: () => void;
}) {
  const metadata = () => props.pending?.metadata;
  const captured = () => metadata()?.captured;
  const preview = () => props.pending?.preview ?? null;
  const targets = () => {
    const meta = metadata();
    if (!meta) return [];
    return meta.uids.filter(
      (uid) => meta.declaredUid == null || uid === meta.declaredUid,
    );
  };
  return (
    <Card
      testID="inventory-import-panel"
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_4,
        gap: SPACE_3,
        alignItems: "stretch",
      }}
    >
      <CardHeading>导入背包快照</CardHeading>
      <FormRow
        label="快照文件路径"
        testID="inventory-file-field"
        labelTestID="inventory-file-label"
      >
        <TextInput
          testID="inventory-file"
          accessibilityLabel="快照文件路径"
          placeholder="背包快照文件路径"
          value={props.path}
          onChange={({ value }) => props.onPathChange(value)}
          style={{ maxWidth: 520 }}
        />
      </FormRow>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Button
          testID="inventory-file-pick"
          label="选择文件…"
          variant="secondary"
          onPress={props.onPick}
        />
        <Button
          testID="inventory-import-read"
          label="读取文件"
          variant="secondary"
          onPress={props.onRead}
        />
      </View>

      <If when={metadata() && !captured()}>
        <FormRow
          label="原始采集时间"
          testID="inventory-captured-field"
          labelTestID="inventory-captured-label"
        >
          <TextInput
            testID="inventory-captured-at"
            accessibilityLabel="原始采集时间（含时区）"
            placeholder="2026-10-09T08:00:00+08:00"
            value={props.pending?.timestamp ?? ""}
            onChange={({ value }) => props.onTimestampChange(value)}
            style={{ maxWidth: 360 }}
          />
        </FormRow>
      </If>

      <If when={metadata()}>
        {(meta) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Text testID="inventory-import-source" style={{ fontSize: BODY, color: p().mutedInk }}>
              {meta().sourceText}
            </Text>
            <Text
              testID="inventory-import-uid"
              style={{
                fontSize: BODY,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {meta().targetLabel}
            </Text>
            <Text
              testID="inventory-import-coverage"
              style={{ fontSize: BODY, color: p().mutedInk }}
            >
              {meta().coverageText}
            </Text>
            <If when={meta().partialCoverage && !(props.pending?.omittedConfirmed ?? false)}>
              <Text style={{ fontSize: META, color: p().mutedInk }}>{meta().partialText}</Text>
            </If>
            <If when={meta().omittedText != null}>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <Text style={{ fontSize: BODY, color: p().ink }}>{meta().omittedText}</Text>
                <Button
                  testID="inventory-import-omitted-toggle"
                  label={
                    props.pending?.omittedConfirmed
                      ? "撤回空库存确认"
                      : "确认缺失类别的库存为空"
                  }
                  variant="secondary"
                  onPress={props.onToggleOmitted}
                />
              </View>
            </If>
            <If when={meta().captured}>
              {(time) => (
                <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                  <Text
                    testID="inventory-import-captured-at"
                    style={{
                      fontSize: BODY,
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {time().text}
                  </Text>
                  <Text
                    testID="inventory-import-timezone"
                    style={{ fontSize: META, color: p().mutedInk }}
                  >
                    {`时区：${meta().timezone}`}
                  </Text>
                </View>
              )}
            </If>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <Each of={targets()} key={(uid) => uid}>
                {(uid) => (
                  <Button
                    testID={`inventory-import-preview-${uid()}`}
                    label={`预览背包导入至 UID ${uid()}`}
                    variant="secondary"
                    onPress={() => props.onPreview(uid())}
                  />
                )}
              </Each>
            </View>
            <If when={meta().missingTarget}>
              <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                <Button
                  testID="inventory-import-open-profile"
                  label="前往账号管理创建 UID 数据空间"
                  variant="secondary"
                  onPress={props.onOpenAccount}
                />
              </View>
            </If>
            <If when={preview()}>
              {(plan) => (
                <View
                  testID="inventory-import-preview"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    padding: SPACE_3,
                    gap: SPACE_2,
                    alignItems: "stretch",
                    borderRadius: RADIUS_CONTROL,
                    backgroundColor: p().subtleCellBg,
                  }}
                >
                  <Text
                    testID="inventory-import-preview-summary"
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "600",
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {plan().summary ?? ""}
                  </Text>
                  <Text
                    testID="inventory-import-preview-time"
                    style={{
                      fontSize: BODY,
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {plan().timeText ?? ""}
                  </Text>
                  <If when={plan().currentSummary}>
                    <Text
                      style={{
                        fontSize: BODY,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {plan().currentSummary ?? ""}
                    </Text>
                  </If>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    {plan().effectText ?? ""}
                  </Text>
                  <If when={plan().canConfirm}>
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                      <Text style={{ fontSize: BODY, color: p().ink }}>
                        {plan().confirmHint ?? ""}
                      </Text>
                      <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
                        <Button
                          testID="inventory-import-confirm"
                          label={plan().confirmLabel ?? "备份并确认导入"}
                          variant="primary"
                          onPress={props.onCommit}
                        />
                      </View>
                    </View>
                  </If>
                </View>
              )}
            </If>
            <View
              testID="inventory-import-message"
              style={{ width: "100%", minWidth: 0 }}
            >
              <NoticeBanner notice={props.message} />
            </View>
            <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
              <Button
                testID="inventory-import-cancel"
                label="取消导入"
                variant="secondary"
                onPress={props.onCancel}
              />
            </View>
          </View>
        )}
      </If>

      <If when={!metadata()}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <View testID="inventory-import-message" style={{ width: "100%", minWidth: 0 }}>
            <NoticeBanner notice={props.message} />
          </View>
          <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
            <Button
              testID="inventory-import-cancel"
              label="取消导入"
              variant="secondary"
              onPress={props.onCancel}
            />
          </View>
        </View>
      </If>
    </Card>
  );
}

function InventorySyncPanel(props: {
  uid: string | null;
  sync: InventoryBrowseResponse["sync"];
  syncing: boolean;
  outcome: SyncOutcome | null;
  onSync: () => void;
  onCancel: () => void;
  onClose: () => void;
}) {
  const available = () => props.sync?.available ?? false;
  const message = () => {
    const outcome = props.outcome;
    if (outcome && outcome.uid === (props.uid ?? "")) return outcome.notice;
    return props.sync?.message ?? null;
  };
  return (
    <Card
      testID="inventory-sync-panel"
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
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
        }}
      >
        <CardHeading>米游社材料同步</CardHeading>
        <Button
          testID="inventory-sync-close"
          label="关闭"
          accessibilityLabel="关闭材料同步面板"
          variant="secondary"
          onPress={props.onClose}
        />
      </View>
      <If
        when={available()}
        else={
          <View testID="inventory-sync-unavailable" style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              {props.sync?.unavailableText ??
                "当前游戏 UID 与授权账号不一致，无法同步材料。"}
            </Text>
          </View>
        }
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <View testID="inventory-sync-status" style={{ width: "100%", minWidth: 0 }}>
            <If
              when={message()}
              else={
                <Text style={{ fontSize: BODY, color: p().ink }}>
                  {props.syncing ? "正在同步养成材料…" : "尚未同步。"}
                </Text>
              }
            >
              {(notice) => <NoticeBanner notice={notice()} />}
            </If>
          </View>
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`同步目标 UID：${props.sync?.accountUid ?? ""}`}
          </Text>
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID="inventory-sync-materials"
              label="同步养成材料"
              variant="secondary"
              disabled={props.syncing}
              onPress={props.onSync}
            />
            <If when={props.syncing}>
              <Button
                testID="inventory-sync-cancel"
                label="取消同步"
                variant="secondary"
                onPress={props.onCancel}
              />
            </If>
          </View>
        </View>
      </If>
    </Card>
  );
}

export function InventoryPage(props: InventoryPageProps) {
  const width = signal(1040);
  const narrow = computed(() => width() < NARROW_CONTENT_WIDTH);
  const columns = computed(() => {
    const current = width();
    if (current < OVERVIEW_ONE_COLUMN_WIDTH) return 1;
    if (current < OVERVIEW_TWO_COLUMN_WIDTH) return 2;
    return 3;
  });
  const selectedIndex = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const historyPage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const category = linkedSignal<InventoryCategoryKey>(() => {
    props.uid();
    return "weapons";
  });
  const page = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const query = linkedSignal(() => {
    props.uid();
    return "";
  });
  const order = linkedSignal(() => {
    props.uid();
    return "rarity";
  });
  const historyOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const importOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const syncOpen = linkedSignal(() => {
    props.uid();
    return false;
  });
  const revision = signal(0);
  const importPath = linkedSignal(() => {
    props.uid();
    return "";
  });
  const importMessage = linkedSignal<InventoryNotice | null>(() => {
    props.uid();
    return null;
  });
  const importPending = linkedSignal<PendingImportState | null>(() => {
    props.uid();
    return null;
  });
  const syncing = linkedSignal(() => {
    props.uid();
    return false;
  });
  const syncOutcome = linkedSignal<SyncOutcome | null>(() => {
    props.uid();
    return null;
  });
  const artifactView = linkedSignal<InventoryArtifactViewKey>(() => {
    props.uid();
    return "all";
  });
  const triageFilter = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const triagePage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const triageRevision = signal(0);
  const triageData = linkedSignal<InventoryArtifactAnalysisResponse | null>(() => {
    props.uid();
    return null;
  });
  const enhanceTarget = linkedSignal(() => {
    props.uid();
    return "all";
  });
  const enhanceSort = linkedSignal<"expectedGain" | "probability">(() => {
    props.uid();
    return "expectedGain";
  });
  const enhancePage = linkedSignal(() => {
    props.uid();
    return 0;
  });
  const enhanceExcluded = linkedSignal<string[]>(() => {
    props.uid();
    return [];
  });
  const enhanceData = linkedSignal<InventoryEnhanceResponse | null>(() => {
    props.uid();
    return null;
  });
  const exporting = linkedSignal(() => {
    props.uid();
    return false;
  });

  const data = computed<InventoryBrowseResponse | null>(() => {
    props.active();
    props.uid();
    revision();
    return browseInventory({
      category: category(),
      order: order(),
      query: query(),
      page: page(),
      pageSize: PAGE_SIZE,
      selectedIndex: selectedIndex(),
      historyPage: historyPage(),
    });
  });

  let triageRequestToken = 0;
  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view === "all") {
      return;
    }
    const selected = selectedIndex();
    const filter = triageFilter();
    const currentPage = triagePage();
    triageRequestToken += 1 + revision() + triageRevision();
    const token = triageRequestToken;
    let active = true;
    loadInventoryTriage({
      selectedIndex: selected,
      view: view === "filters" ? "filters" : "triage",
      filter,
      page: currentPage,
    })
      .then((response) => {
        if (!active || token !== triageRequestToken) return;
        if (response.uid != null && response.uid !== uid) return;
        triageData.set(response);
      })
      .catch(() => {
        if (!active || token !== triageRequestToken) return;
        triageData.set({ available: false, error: "无法读取整理分析" });
      });
    return () => {
      active = false;
    };
  });

  let enhanceRequestToken = 0;
  effect(() => {
    if (!props.active()) return;
    const uid = props.uid();
    const currentCategory = category();
    const view = artifactView();
    if (uid == null || currentCategory !== "artifacts" || view !== "enhance") {
      return;
    }
    const selected = selectedIndex();
    const target = enhanceTarget();
    const sort = enhanceSort();
    const excluded = enhanceExcluded();
    const currentPage = enhancePage();
    enhanceRequestToken += 1 + revision();
    const token = enhanceRequestToken;
    let active = true;
    loadInventoryEnhance({
      selectedIndex: selected,
      targetId: target,
      sort,
      excludedIds: excluded,
      page: currentPage,
    })
      .then((response) => {
        if (!active || token !== enhanceRequestToken) return;
        if (response.uid != null && response.uid !== uid) return;
        enhanceData.set(response);
      })
      .catch(() => {
        if (!active || token !== enhanceRequestToken) return;
        enhanceData.set({ available: false, error: "无法读取强化推荐" });
      });
    return () => {
      active = false;
    };
  });

  const selectCategory = (next: string) => {
    category.set(next as InventoryCategoryKey);
    page.set(0);
    triageData.set(null);
    enhanceData.set(null);
    if (next === "materials") {
      if (order() === "level") order.set("rarity");
    } else if (order() === "quantity") {
      order.set("rarity");
    }
  };

  const selectArtifactView = (next: string) => {
    artifactView.set(next as InventoryArtifactViewKey);
    triagePage.set(0);
    triageData.set(null);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const selectEnhanceTarget = (next: string) => {
    enhanceTarget.set(next);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const selectEnhanceSort = (next: string) => {
    enhanceSort.set(next === "probability" ? "probability" : "expectedGain");
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const removeEnhanceCandidate = (artifactId: string) => {
    if (enhanceExcluded().includes(artifactId)) return;
    enhanceExcluded.set([...enhanceExcluded(), artifactId]);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const restoreEnhanceCandidates = () => {
    enhanceExcluded.set([]);
    enhancePage.set(0);
    enhanceData.set(null);
  };

  const selectTriageFilter = (next: string) => {
    triageFilter.set(next);
    triagePage.set(0);
    triageData.set(null);
  };

  const updateTriageSettings = (patch: Partial<InventoryTriageSettings>) => {
    const response = saveInventoryTriageSettings(patch);
    if (!response.ok) {
      if (response.message) {
        notify({
          tone: noticeTone(response.message.tone),
          message: response.message.message,
        });
      }
      return;
    }
    triageRevision.update((value) => value + 1);
  };

  const exportSnapshot = () => {
    if (exporting()) return;
    exporting.set(true);
    exportInventorySnapshot()
      .then((response) => {
        exporting.set(false);
        if (response.message) {
          notify({
            tone: noticeTone(response.message.tone),
            message: response.message.message,
          });
        }
      })
      .catch(() => {
        exporting.set(false);
        notify({ tone: "danger", message: "导出背包快照失败" });
      });
  };

  const readFile = (path: string) => {
    importMessage.set(null);
    importPending.set(null);
    const response = readInventoryImport(path);
    if (!response.ok || !response.metadata) {
      importMessage.set(response.message ?? null);
      return;
    }
    const metadata = response.metadata;
    importPending.set({
      metadata,
      timestamp: metadata.suggestedTime,
      omittedConfirmed: false,
      preview: null,
    });
  };

  const pickFile = () => {
    pickInventoryFile("inventory")
      .then((response) => {
        if (response.error) {
          importMessage.set({ tone: "danger", message: response.error });
          return;
        }
        if (!response.path) return;
        importPath.set(response.path);
        readFile(response.path);
      })
      .catch(() => {});
  };

  const clearFileState = () => {
    importPending.set(null);
    importMessage.set(null);
  };

  const updateTimestamp = (value: string) => {
    const current = importPending();
    if (!current) return;
    importPending.set({ ...current, timestamp: value, preview: null });
    importMessage.set(null);
  };

  const toggleOmitted = () => {
    const current = importPending();
    if (!current) return;
    importPending.set({
      ...current,
      omittedConfirmed: !current.omittedConfirmed,
      preview: null,
    });
    importMessage.set(null);
  };

  const previewImport = (uid: string) => {
    const current = importPending();
    if (!current) return;
    importMessage.set(null);
    const response = previewInventoryImport({
      token: current.metadata.token,
      uid,
      timestamp: current.timestamp,
      omittedConfirmed: current.omittedConfirmed,
    });
    if (!response.ok) {
      importPending.set({ ...current, preview: null });
      importMessage.set(response.message ?? null);
      return;
    }
    importPending.set({ ...current, preview: response });
  };

  const commitImport = () => {
    const current = importPending();
    const preview = current?.preview;
    if (!current || !preview || preview.previewToken == null) return;
    commitInventoryImport({
      token: current.metadata.token,
      previewToken: preview.previewToken,
    })
      .then((response) => {
        if (!response.ok) {
          importMessage.set(response.message ?? null);
          return;
        }
        importMessage.set(response.message ?? null);
        const latest = importPending();
        if (latest) importPending.set({ ...latest, preview: null });
        revision.update((value) => value + 1);
      })
      .catch(() => {});
  };

  const cancelImport = () => {
    const response = cancelInventoryImport();
    if (response.message) {
      importMessage.set(response.message);
    }
    importPending.set(null);
  };

  const runSync = () => {
    if (syncing()) return;
    syncing.set(true);
    syncOutcome.set(null);
    syncInventoryMaterials()
      .then((response) => {
        syncing.set(false);
        if (response.message) {
          const accountUid = data()?.sync?.accountUid ?? props.uid() ?? "";
          syncOutcome.set({ uid: accountUid, notice: response.message });
        }
        if (response.ok) revision.update((value) => value + 1);
      })
      .catch(() => {
        syncing.set(false);
      });
  };

  const cancelSync = () => {
    if (!syncing()) return;
    const response = cancelInventorySync();
    syncing.set(false);
    if (response.message) {
      const accountUid = data()?.sync?.accountUid ?? props.uid() ?? "";
      syncOutcome.set({ uid: accountUid, notice: response.message });
    }
  };

  const openDetail = (link: LinkRef) => {
    openEncyclopediaDetail(
      { category: link.category, slug: link.slug },
      { origin: "inventory", trailName: link.trailName ?? link.name },
    );
  };

  const shellPadding = () => (narrow() ? SPACE_3 : SPACE_7);
  const openAccount = () => props.onOpenAccount();

  return (
    <Scroll testID="launcher-inventory-scroll" style={{ flex: 1, minHeight: 0, minWidth: 0 }}>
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
          <PageHeader
            title="背包仓库"
            actions={
              <>
                <Button
                  testID="inventory-export-snapshot"
                  label="导出背包快照"
                  variant="secondary"
                  disabled={
                    data()?.uid == null ||
                    data()?.hasHistory === false ||
                    exporting()
                  }
                  onPress={exportSnapshot}
                />
                <Button
                  testID="inventory-import-toggle"
                  label="导入背包快照"
                  variant="secondary"
                  onPress={() => importOpen.update((open) => !open)}
                />
                <Button
                  testID="inventory-sync-toggle"
                  label="材料同步"
                  variant="secondary"
                  disabled={data()?.uid == null}
                  expanded={syncOpen()}
                  onPress={() => syncOpen.update((open) => !open)}
                />
              </>
            }
          />

          <If when={importOpen()}>
            <InventoryImportPanel
              path={importPath()}
              onPathChange={(value) => {
                importPath.set(value);
                clearFileState();
              }}
              pending={importPending()}
              message={importMessage()}
              onPick={pickFile}
              onRead={() => readFile(importPath())}
              onTimestampChange={updateTimestamp}
              onToggleOmitted={toggleOmitted}
              onPreview={previewImport}
              onCommit={commitImport}
              onCancel={cancelImport}
              onOpenAccount={openAccount}
            />
          </If>

          <If when={syncOpen()}>
            <InventorySyncPanel
              uid={props.uid()}
              sync={data()?.sync}
              syncing={syncing()}
              outcome={syncOutcome()}
              onSync={runSync}
              onCancel={cancelSync}
              onClose={() => syncOpen.set(false)}
            />
          </If>

          <If
            when={!data()?.available && data()?.error}
            else={
              <If
                when={data()?.uid == null}
                else={
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                    <If
                      when={data()?.hasHistory === false}
                      else={
                        <InventoryBrowser
                          data={data()}
                          columns={columns()}
                          category={category()}
                          order={order()}
                          page={page()}
                          query={query()}
                          historyPage={historyPage()}
                          historyOpen={historyOpen()}
                          selectedIndex={selectedIndex()}
                          onToggleHistory={() => historyOpen.update((open) => !open)}
                          onHistoryPage={(next) => historyPage.set(next)}
                          onSelectHistory={(index) => {
                            selectedIndex.set(index);
                            page.set(0);
                            triagePage.set(0);
                            triageData.set(null);
                            enhancePage.set(0);
                            enhanceExcluded.set([]);
                            enhanceData.set(null);
                          }}
                          onCategory={selectCategory}
                          artifactView={artifactView()}
                          triageData={triageData()}
                          triageFilter={triageFilter()}
                          triagePage={triagePage()}
                          onArtifactView={selectArtifactView}
                          onTriageFilter={selectTriageFilter}
                          onTriagePage={(next) => triagePage.set(next)}
                          onSaveTriageSettings={updateTriageSettings}
                          enhanceData={enhanceData()}
                          enhanceTarget={enhanceTarget()}
                          enhanceSort={enhanceSort()}
                          onEnhanceTarget={selectEnhanceTarget}
                          onEnhanceSort={selectEnhanceSort}
                          onEnhancePage={(next) => enhancePage.set(next)}
                          onRemoveEnhance={removeEnhanceCandidate}
                          onRestoreEnhance={restoreEnhanceCandidates}
                          onOrder={(next) => {
                            order.set(next);
                            page.set(0);
                          }}
                          onQuery={(value) => {
                            query.set(value);
                            page.set(0);
                          }}
                          onPage={(next) => page.set(next)}
                          onOpenImport={() => importOpen.set(true)}
                          onOpenDetail={openDetail}
                        />
                      }
                    >
                      <EmptyState
                        testID="inventory-empty-snapshot"
                        title="暂无背包快照"
                        action={
                          <Button
                            testID="inventory-empty-import"
                            label="导入背包快照"
                            variant="primary"
                            onPress={() => importOpen.set(true)}
                          />
                        }
                      />
                    </If>
                  </View>
                }
              >
                <EmptyState
                  testID="inventory-empty-state"
                  title="尚未选择游戏 UID"
                  action={
                    <Button
                      testID="inventory-empty-cta"
                      label="前往账号管理"
                      variant="primary"
                      onPress={openAccount}
                    />
                  }
                />
              </If>
            }
          >
            <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包数据"} />
          </If>
        </View>
      </View>
    </Scroll>
  );
}

function InventoryBrowser(props: {
  data: InventoryBrowseResponse | null;
  columns: number;
  category: InventoryCategoryKey;
  order: string;
  page: number;
  query: string;
  historyPage: number;
  historyOpen: boolean;
  selectedIndex: number;
  artifactView: InventoryArtifactViewKey;
  triageData: InventoryArtifactAnalysisResponse | null;
  triageFilter: string;
  triagePage: number;
  enhanceData: InventoryEnhanceResponse | null;
  enhanceTarget: string;
  enhanceSort: "expectedGain" | "probability";
  onToggleHistory: () => void;
  onHistoryPage: (page: number) => void;
  onSelectHistory: (index: number) => void;
  onCategory: (category: string) => void;
  onArtifactView: (view: string) => void;
  onTriageFilter: (filter: string) => void;
  onTriagePage: (page: number) => void;
  onSaveTriageSettings: (patch: Partial<InventoryTriageSettings>) => void;
  onEnhanceTarget: (targetId: string) => void;
  onEnhanceSort: (sort: string) => void;
  onEnhancePage: (page: number) => void;
  onRemoveEnhance: (artifactId: string) => void;
  onRestoreEnhance: () => void;
  onOrder: (order: string) => void;
  onQuery: (query: string) => void;
  onPage: (page: number) => void;
  onOpenImport: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const data = () => props.data;
  const history = () => data()?.history;
  const status = () => data()?.status;
  const rows = () => data()?.rows ?? [];
  const visibleColumns = () =>
    Math.max(1, Math.min(props.columns, rows().length));
  const gridMaxWidth = () =>
    visibleColumns() * 500 + (visibleColumns() - 1) * SPACE_3;
  const orders = () => data()?.orders ?? [];
  const historyItems = () => history()?.items ?? [];
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <PageToolbar testID="inventory-toolbar">
        <SegmentedControl
          label="背包分类"
          testID="inventory-category"
          value={props.category}
          options={CATEGORY_OPTIONS}
          onChange={props.onCategory}
        />
        <If when={props.category === "artifacts"}>
          <SegmentedControl
            label="圣遗物视图"
            testID="inventory-artifact-view"
            value={props.artifactView}
            options={ARTIFACT_VIEW_OPTIONS}
            onChange={props.onArtifactView}
          />
        </If>
        <If when={props.category !== "artifacts" || props.artifactView === "all"}>
          <SegmentedControl
            label="背包排序"
            testID="inventory-order"
            value={props.order}
            options={orders().map((option) => ({
              value: option.key,
              label: option.label,
              testID: option.testId,
            }))}
            onChange={props.onOrder}
          />
        </If>
        <If when={props.category !== "artifacts" || props.artifactView === "all"}>
          <View style={{ flex: 1, minWidth: 180, maxWidth: 320 }}>
            <CompactField
              label="查找背包物品"
              testID="inventory-search-field"
              labelTestID="inventory-search-label"
            >
              <TextInput
                testID="inventory-search"
                accessibilityLabel="查找背包物品"
                placeholder="按名称、类型或品质查找"
                value={props.query}
                onChange={({ value }) => props.onQuery(value)}
              />
            </CompactField>
          </View>
        </If>
      </PageToolbar>

      <If when={data()?.categoryRecordsMissing || data()?.missingText != null}>
        <Text style={{ fontSize: CONTROL, color: p().ink }}>
          {data()?.missingText ?? ""}
        </Text>
      </If>

      <If
        when={status()}
        else={
          <If when={data()?.error != null}>
            <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包快照"} />
          </If>
        }
      >
        {(current) => (
          <View
            testID="inventory-status-strip"
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              alignItems: "center",
              justifyContent: "space-between",
              gap: SPACE_2,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_1,
              borderRadius: RADIUS_CONTROL,
              backgroundColor: p().subtleCellBg,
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
              <If when={current().stale}>
                <View testID="inventory-stale-badge">
                  <PillBadge label="数据已过期" tone="warning" />
                </View>
              </If>
              <StatusField label="UID" value={current().uid} />
              <StatusField label="来源" value={current().sourceLabel} />
              <StatusField
                label="上次采集"
                value={current().capturedDisplay}
                relative={current().capturedRelative}
              />
              <StatusField label="快照" value={current().kind} />
            </View>
            <If when={current().stale}>
              <Button
                testID="inventory-stale-import"
                label="导入新快照"
                variant="secondary"
                onPress={props.onOpenImport}
              />
            </If>
          </View>
        )}
      </If>

      <If when={(data()?.historyTotal ?? 0) > 1}>
        <DisclosureSection
          toggleTestID="inventory-history-toggle"
          contentTestID="inventory-history-panel"
          title="背包快照历史"
          summary={`共 ${data()?.historyTotal ?? 0} 份快照`}
          open={props.historyOpen}
          onToggle={props.onToggleHistory}
        >
          <View
            style={{
              width: "100%",
              minWidth: 0,
              padding: SPACE_3,
              gap: SPACE_2,
              alignItems: "stretch",
              borderRadius: RADIUS_CONTROL,
              backgroundColor: p().subtleCellBg,
            }}
          >
            <Each of={historyItems()} key={(item) => String(item.index)}>
              {(item) => (
                <Button
                  testID={`inventory-history-${item().index}`}
                  label={item().label}
                  variant="secondary"
                  onPress={() => props.onSelectHistory(item().index)}
                  style={{ alignSelf: "stretch", justifyContent: "flex-start" }}
                />
              )}
            </Each>
            <If when={(history()?.pageCount ?? 1) > 1}>
              <Pagination
                testID="inventory-history-pager"
                page={history()?.page ?? 0}
                pageCount={history()?.pageCount ?? 1}
                prevTestID="inventory-history-prev"
                nextTestID="inventory-history-next"
                prevLabel="上一页快照"
                nextLabel="下一页快照"
                statusTestID="inventory-history-status"
                status={history()?.status ?? ""}
                showStatus={(history()?.status ?? "") !== ""}
                hideDisabled
                onChange={props.onHistoryPage}
              />
            </If>
          </View>
        </DisclosureSection>
      </If>

      <If when={data()?.error != null && status() != null}>
        <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包快照"} />
      </If>

      <If when={props.category === "artifacts" && props.artifactView === "triage"}>
        <InventoryTriageView
          data={props.triageData}
          columns={props.columns}
          filter={props.triageFilter}
          onFilter={props.onTriageFilter}
          onPage={props.onTriagePage}
          onSaveSettings={props.onSaveTriageSettings}
          onOpenDetail={props.onOpenDetail}
        />
      </If>

      <If when={props.category === "artifacts" && props.artifactView === "filters"}>
        <InventoryFilterRules data={props.triageData} />
      </If>

      <If when={props.category === "artifacts" && props.artifactView === "enhance"}>
        <InventoryEnhanceView
          data={props.enhanceData}
          columns={props.columns}
          targetId={props.enhanceTarget}
          sort={props.enhanceSort}
          onTarget={props.onEnhanceTarget}
          onSort={props.onEnhanceSort}
          onPage={props.onEnhancePage}
          onRemove={props.onRemoveEnhance}
          onRestore={props.onRestoreEnhance}
          onOpenDetail={props.onOpenDetail}
        />
      </If>

      <If when={props.category !== "artifacts" || props.artifactView === "all"}>
        <If when={data()?.emptyKind != null}>
          <EmptyState
            testID={
              data()?.emptyKind === "no-match"
                ? "inventory-empty-filter"
                : "inventory-empty-category"
            }
            title={data()?.emptyTitle ?? ""}
            message={data()?.emptyMessage || undefined}
            action={
              data()?.emptyKind === "no-match" ? (
                <Button
                  label="清除搜索"
                  variant="secondary"
                  onPress={() => props.onQuery("")}
                />
              ) : undefined
            }
          />
        </If>

        <If when={(data()?.total ?? 0) > 0}>
          <View
            testID="inventory-summary"
            style={{ width: "100%", minWidth: 0 }}
          >
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {data()?.summary ?? ""}
            </Text>
          </View>
          <View
            style={{
              width: "100%",
              minWidth: 0,
              alignItems: "center",
            }}
          >
            <View
              testID="inventory-list"
              style={{
                width: "100%",
                maxWidth: gridMaxWidth(),
                minWidth: 0,
                display: "grid",
                gridTemplateColumns: `repeat(${visibleColumns()}, minmax(0, 1fr))`,
                gap: SPACE_3,
              }}
            >
              <Each of={rows()} key={(row) => `${row.kind}-${row.key}-${row.index}`}>
                {(row) => <ItemCard row={row()} onOpenDetail={props.onOpenDetail} />}
              </Each>
            </View>
          </View>
          <Pagination
            testID="inventory-pager"
            page={data()?.page ?? 0}
            pageCount={data()?.pageCount ?? 1}
            prevTestID="inventory-page-prev"
            nextTestID="inventory-page-next"
            prevLabel="上一页背包"
            nextLabel="下一页背包"
            showStatus={false}
            hideDisabled
            onChange={props.onPage}
          />
        </If>
      </If>
    </View>
  );
}

function TriageSettingsCard(props: {
  settings: InventoryTriageSettings;
  onSave: (patch: Partial<InventoryTriageSettings>) => void;
}) {
  const thresholdOptions = () => {
    const preset = [4, 8, 12, 16, 20];
    const current = props.settings.highLevelMin;
    const values = preset.includes(current)
      ? preset
      : [...preset, current].sort((left, right) => left - right);
    return values.map((value) => ({
      value: String(value),
      label: `+${value}`,
    }));
  };
  return (
    <Card
      testID="inventory-triage-settings"
      style={{
        width: "100%",
        minWidth: 0,
        alignItems: "stretch",
        padding: SPACE_4,
        gap: SPACE_3,
      }}
    >
      <CardHeading>整理保护</CardHeading>
      <Hairline />
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
          gap: SPACE_4,
        }}
      >
        <SwitchRow
          testID="inventory-triage-protect-four-star"
          label="四星保护"
          checked={props.settings.protectFourStar}
          onChange={(checked) => props.onSave({ protectFourStar: checked })}
        />
        <SwitchRow
          testID="inventory-triage-protect-equipped"
          label="已装备保护"
          checked={props.settings.protectEquipped}
          onChange={(checked) => props.onSave({ protectEquipped: checked })}
        />
        <SwitchRow
          testID="inventory-triage-protect-high-level"
          label="高等级保护"
          checked={props.settings.protectHighLevel}
          onChange={(checked) => props.onSave({ protectHighLevel: checked })}
        />
      </View>
      <If when={props.settings.protectHighLevel}>
        <FormRow
          label="高等级保护阈值"
          testID="inventory-triage-level-field"
          labelTestID="inventory-triage-level-label"
        >
          <SelectControl
            testID="inventory-triage-level"
            label="高等级保护阈值"
            value={String(props.settings.highLevelMin)}
            options={thresholdOptions()}
            onChange={(value) => props.onSave({ highLevelMin: Number(value) })}
            style={{ width: 140 }}
          />
        </FormRow>
      </If>
    </Card>
  );
}

function TriageCard(props: {
  row: InventoryTriageRow;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const metaText = () =>
    [row().targetLabel ?? "", row().scoreText ?? ""]
      .filter((part) => part !== "")
      .join(" · ");
  return (
    <Card
      testID={row().cardTestId}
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
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind={row().kind}
          rarity={row().rarity}
          accessibilityLabel={`${row().name} · ${row().categoryLabel}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink, minWidth: 0 }}>
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: p().bodyInk,
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <PageToolbar>
        <PillBadge label={row().categoryLabel} tone={row().categoryTone} />
        <RarityBadge rarity={row().rarity} />
      </PageToolbar>
      <If when={metaText() !== ""}>
        <Text
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {metaText()}
        </Text>
      </If>
      <View
        testID={row().rulesTestId}
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_2,
          gap: SPACE_1,
          borderRadius: RADIUS_INNER,
          backgroundColor: p().subtleCellBg,
        }}
      >
        <Each of={row().rules} key={(rule) => `${rule.kind}-${rule.text}`}>
          {(rule) => (
            <Text style={{ fontSize: BODY, color: p().bodyInk, minWidth: 0 }}>
              {rule().text}
            </Text>
          )}
        </Each>
      </View>
      <If
        when={row().link}
        else={
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {row().missingText ?? "暂无对应资料"}
          </Text>
        }
      >
        {(link) => (
          <QuietLink
            testID={link().testId}
            label="查看资料"
            onPress={() => props.onOpenDetail(link())}
          />
        )}
      </If>
    </Card>
  );
}

function InventoryTriageView(props: {
  data: InventoryArtifactAnalysisResponse | null;
  columns: number;
  filter: string;
  onFilter: (filter: string) => void;
  onPage: (page: number) => void;
  onSaveSettings: (patch: Partial<InventoryTriageSettings>) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const response = () => props.data;
  const triage = () => response()?.triage ?? null;
  const rows = () => triage()?.rows ?? [];
  const summary = () => response()?.summary ?? [];
  const visibleColumns = () =>
    Math.max(1, Math.min(props.columns, rows().length));
  const gridMaxWidth = () =>
    visibleColumns() * 500 + (visibleColumns() - 1) * SPACE_3;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-triage-loading"
          label="正在计算整理建议…"
        />
      </If>
      <If when={response()?.error != null}>
        <AlertBanner
          tone="danger"
          message={response()?.error ?? "无法读取整理分析"}
        />
      </If>
      <If when={response()?.settings}>
        {(settings) => (
          <TriageSettingsCard
            settings={settings()}
            onSave={props.onSaveSettings}
          />
        )}
      </If>
      <If when={summary().length > 0}>
        <View
          testID="inventory-triage-filters"
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <Each of={summary()} key={(item) => item.key}>
            {(item) => (
              <FilterChip
                testID={`inventory-triage-filter-${item().key}`}
                label={`${item().label} (${item().count})`}
                selected={props.filter === item().key}
                onPress={() => props.onFilter(item().key)}
              />
            )}
          </Each>
        </View>
      </If>
      <If when={triage() != null && (triage()?.total ?? 0) > 0}>
        <View
          testID="inventory-triage-summary"
          style={{ width: "100%", minWidth: 0 }}
        >
          <Text
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`整理清单 · 共 ${triage()?.total ?? 0} 件 · 第 ${(triage()?.page ?? 0) + 1}/${triage()?.pageCount ?? 1} 页`}
          </Text>
        </View>
        <View style={{ width: "100%", minWidth: 0, alignItems: "center" }}>
          <View
            testID="inventory-triage-list"
            style={{
              width: "100%",
              maxWidth: gridMaxWidth(),
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: `repeat(${visibleColumns()}, minmax(0, 1fr))`,
              gap: SPACE_3,
            }}
          >
            <Each of={rows()} key={(row) => row.cardTestId}>
              {(row) => (
                <TriageCard row={row()} onOpenDetail={props.onOpenDetail} />
              )}
            </Each>
          </View>
        </View>
        <Pagination
          testID="inventory-triage-pager"
          page={triage()?.page ?? 0}
          pageCount={triage()?.pageCount ?? 1}
          prevTestID="inventory-triage-prev"
          nextTestID="inventory-triage-next"
          prevLabel="上一页整理"
          nextLabel="下一页整理"
          showStatus={false}
          hideDisabled
          onChange={props.onPage}
        />
      </If>
      <If
        when={
          triage() != null &&
          (triage()?.total ?? 0) === 0 &&
          response()?.error == null
        }
      >
        <EmptyState
          testID="inventory-triage-empty"
          title={
            props.filter === "all"
              ? "当前快照没有圣遗物"
              : "没有符合条件的圣遗物"
          }
          action={
            props.filter !== "all" ? (
              <Button
                label="查看全部建议"
                variant="secondary"
                onPress={() => props.onFilter("all")}
              />
            ) : undefined
          }
        />
      </If>
    </View>
  );
}

function EnhanceCard(props: {
  row: InventoryEnhanceRow;
  onRemove: (artifactId: string) => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const row = () => props.row;
  const substatText = () =>
    (row().artifact?.substats ?? []).map((item) => item.text).join(" · ");
  const unactivatedText = () =>
    (row().artifact?.unactivated ?? []).map((item) => item.text).join(" · ");
  const probabilityLabel = () => (row().starter ? "起手达标" : "提升概率");
  const probabilityValue = () => {
    const value = row().starter ? row().starterProbability : row().improvementProbability;
    return value == null ? "—" : `${(value * 100).toFixed(1)}%`;
  };
  const gainValue = () => {
    const value = row().expectedPositiveGain;
    return value == null ? null : `+${value.toFixed(2)}`;
  };
  return (
    <Card
      testID={row().cardTestId}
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
          alignItems: "flex-start",
          gap: SPACE_2,
        }}
      >
        <ItemIcon
          icon={row().icon}
          testId={row().iconTestId}
          kind="artifact"
          rarity={row().rarity}
          accessibilityLabel={`${row().name} · ${row().slotLabel}`}
        />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink, minWidth: 0 }}>
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: p().bodyInk,
                fontVariant: ["tabular-nums"],
                minWidth: 0,
              }}
            >
              {row().subtitle}
            </Text>
          </View>
        </View>
      </View>
      <View
        testID={row().targetsTestId}
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_1,
        }}
      >
        <If when={row().targetLabel != null}>
          <PillBadge label={row().targetLabel ?? ""} tone="accent" />
        </If>
        <Each of={row().otherTargetLabels} key={(label) => label}>
          {(label) => <PillBadge label={label()} />}
        </Each>
        <RarityBadge rarity={row().rarity} />
      </View>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
        <Text
          style={{
            fontSize: BODY,
            color: p().bodyInk,
            fontVariant: ["tabular-nums"],
            minWidth: 0,
          }}
        >
          {row().mainStatText}
        </Text>
        <If when={substatText() !== ""}>
          <Text
            style={{
              fontSize: BODY,
              color: p().bodyInk,
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {substatText()}
          </Text>
        </If>
        <If when={unactivatedText() !== ""}>
          <Text
            style={{
              fontSize: BODY,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
              minWidth: 0,
            }}
          >
            {unactivatedText()}
          </Text>
        </If>
      </View>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          padding: SPACE_2,
          gap: SPACE_3,
          borderRadius: RADIUS_INNER,
          backgroundColor: p().subtleCellBg,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-start",
        }}
      >
        <View style={{ minWidth: 88, gap: SPACE_1 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>下一检查点</Text>
          <Text
            testID={row().checkpointTestId}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`+${row().nextCheckpoint}`}
          </Text>
        </View>
        <View style={{ minWidth: 96, gap: SPACE_1 }}>
          <Text style={{ fontSize: META, color: p().mutedInk }}>{probabilityLabel()}</Text>
          <Text
            testID={row().probabilityTestId}
            style={{
              fontSize: CONTROL,
              fontWeight: "600",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {probabilityValue()}
          </Text>
        </View>
        <If when={gainValue() !== null}>
          <View style={{ minWidth: 112, gap: SPACE_1 }}>
            <Text style={{ fontSize: META, color: p().mutedInk }}>整套期望增分</Text>
            <Text
              testID={row().gainTestId}
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {gainValue() ?? ""}
            </Text>
          </View>
        </If>
      </View>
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
        <If
          when={row().link}
          else={
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {row().missingText ?? "暂无对应资料"}
            </Text>
          }
        >
          {(link) => (
            <QuietLink
              testID={link().testId}
              label="查看资料"
              onPress={() => props.onOpenDetail(link())}
            />
          )}
        </If>
        <Button
          testID={row().removeTestId}
          label="移出本轮"
          variant="secondary"
          onPress={() => props.onRemove(row().artifactId)}
        />
      </View>
    </Card>
  );
}

function InventoryEnhanceView(props: {
  data: InventoryEnhanceResponse | null;
  columns: number;
  targetId: string;
  sort: "expectedGain" | "probability";
  onTarget: (targetId: string) => void;
  onSort: (sort: string) => void;
  onPage: (page: number) => void;
  onRemove: (artifactId: string) => void;
  onRestore: () => void;
  onOpenDetail: (link: LinkRef) => void;
}) {
  const response = () => props.data;
  const rows = () => response()?.rows ?? [];
  const targets = () => response()?.targets ?? [];
  const visibleColumns = () =>
    Math.max(1, Math.min(props.columns, rows().length));
  const gridMaxWidth = () =>
    visibleColumns() * 500 + (visibleColumns() - 1) * SPACE_3;
  const targetOptions = () => [
    { value: "all", label: "全部角色" },
    ...targets().map((target) => ({
      value: target.targetId,
      label: `${target.label} (${target.count})`,
      testID: `inventory-enhance-target-option-${target.targetId}`,
    })),
  ];
  const emptyTitle = () => {
    if (props.targetId !== "all") return "当前角色没有可强化的圣遗物";
    if ((response()?.excludedCount ?? 0) > 0) return "本轮推荐已全部移出";
    return "当前快照没有可强化的圣遗物";
  };
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-enhance-loading"
          label="正在计算强化推荐…"
        />
      </If>
      <If when={response()?.error != null}>
        <AlertBanner
          tone="danger"
          message={response()?.error ?? "无法读取强化推荐"}
        />
      </If>
      <If when={props.data != null && response()?.error == null}>
        <PageToolbar testID="inventory-enhance-toolbar">
          <CompactField
            label="目标角色"
            testID="inventory-enhance-target-field"
            labelTestID="inventory-enhance-target-label"
          >
            <SelectControl
              label="目标角色"
              dense
              testID="inventory-enhance-target"
              menuTestID="inventory-enhance-target-menu"
              value={props.targetId}
              options={targetOptions()}
              onChange={props.onTarget}
              style={{ width: 220 }}
              menuWidth={280}
            />
          </CompactField>
          <CompactField
            label="排序方式"
            testID="inventory-enhance-sort-field"
            labelTestID="inventory-enhance-sort-label"
          >
            <SegmentedControl
              label="排序方式"
              testID="inventory-enhance-sort"
              value={props.sort}
              options={[
                { value: "expectedGain", label: "期望增分" },
                { value: "probability", label: "提升概率" },
              ]}
              onChange={props.onSort}
            />
          </CompactField>
          <View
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
            <Text
              testID="inventory-enhance-excluded-count"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`已移出 ${response()?.excludedCount ?? 0} 件`}
            </Text>
            <Button
              testID="inventory-enhance-restore-all"
              label="恢复全部移出"
              variant="secondary"
              disabled={(response()?.excludedCount ?? 0) === 0}
              onPress={props.onRestore}
            />
          </View>
        </PageToolbar>
        <If when={(response()?.total ?? 0) > 0}>
          <View
            testID="inventory-enhance-summary"
            style={{ width: "100%", minWidth: 0 }}
          >
            <Text
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`强化推荐 · 共 ${response()?.total ?? 0} 件 · 第 ${(response()?.page ?? 0) + 1}/${response()?.pageCount ?? 1} 页`}
            </Text>
          </View>
          <View style={{ width: "100%", minWidth: 0, alignItems: "center" }}>
            <View
              testID="inventory-enhance-list"
              style={{
                width: "100%",
                maxWidth: gridMaxWidth(),
                minWidth: 0,
                display: "grid",
                gridTemplateColumns: `repeat(${visibleColumns()}, minmax(0, 1fr))`,
                gap: SPACE_3,
              }}
            >
              <Each of={rows()} key={(row) => row.cardTestId}>
                {(row) => (
                  <EnhanceCard
                    row={row()}
                    onRemove={props.onRemove}
                    onOpenDetail={props.onOpenDetail}
                  />
                )}
              </Each>
            </View>
          </View>
          <Pagination
            testID="inventory-enhance-pager"
            page={response()?.page ?? 0}
            pageCount={response()?.pageCount ?? 1}
            prevTestID="inventory-enhance-prev"
            nextTestID="inventory-enhance-next"
            prevLabel="上一页推荐"
            nextLabel="下一页推荐"
            showStatus={false}
            hideDisabled
            onChange={props.onPage}
          />
        </If>
        <If when={(response()?.total ?? 0) === 0}>
          <EmptyState
            testID="inventory-enhance-empty"
            title={emptyTitle()}
            action={
              props.targetId !== "all" ? (
                <Button
                  testID="inventory-enhance-empty-all"
                  label="查看全部角色"
                  variant="secondary"
                  onPress={() => props.onTarget("all")}
                />
              ) : (response()?.excludedCount ?? 0) > 0 ? (
                <Button
                  testID="inventory-enhance-empty-restore"
                  label="恢复全部移出"
                  variant="primary"
                  onPress={props.onRestore}
                />
              ) : undefined
            }
          />
        </If>
      </If>
    </View>
  );
}

function InventoryFilterRules(props: {
  data: InventoryArtifactAnalysisResponse | null;
}) {
  const plan = () => props.data?.filters ?? null;
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={props.data == null}>
        <LoadingNote
          testID="inventory-filter-loading"
          label="正在生成刷本规则…"
        />
      </If>
      <If when={props.data?.error != null}>
        <AlertBanner
          tone="danger"
          message={props.data?.error ?? "无法读取整理分析"}
        />
      </If>
      <If when={plan()}>
        {(current) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
            <Text
              testID="inventory-filter-summary"
              style={{
                fontSize: META,
                color: p().mutedInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {`已合并 ${current().targetCount} 个配装目标 · ${current().sets.length} 组套装规则`}
            </Text>
            <View
              testID="inventory-filter-list"
              style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
            >
              <Each of={current().sets} key={(set) => set.cardTestId}>
                {(set) => (
                  <Card
                    testID={set().cardTestId}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      alignItems: "stretch",
                      padding: SPACE_4,
                      gap: SPACE_3,
                    }}
                  >
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                      <CardHeading>{set().setLabel}</CardHeading>
                      <Text
                        style={{
                          fontSize: META,
                          color: p().mutedInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {set().targetsText}
                      </Text>
                    </View>
                    <Hairline />
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                      <Each of={set().slots} key={(slot) => slot.cardTestId}>
                        {(slot, slotIndex) => (
                          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                            <If when={slotIndex() > 0}>
                              <Hairline />
                            </If>
                            <View
                              testID={slot().cardTestId}
                              style={{
                                width: "100%",
                                minWidth: 0,
                                flexDirection: "row",
                                alignItems: "flex-start",
                                gap: SPACE_3,
                              }}
                            >
                              <View style={{ width: LABEL_SPINE, flexShrink: 0 }}>
                                <Text
                                  style={{
                                    fontSize: BODY,
                                    fontWeight: "500",
                                    color: p().ink,
                                  }}
                                >
                                  {slot().slotLabel}
                                </Text>
                              </View>
                              <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
                                <Text style={{ fontSize: BODY, color: p().ink, minWidth: 0 }}>
                                  {slot().mainText}
                                </Text>
                                <Text
                                  style={{
                                    fontSize: BODY,
                                    color: p().bodyInk,
                                    minWidth: 0,
                                  }}
                                >
                                  {slot().substatText}
                                </Text>
                              </View>
                            </View>
                          </View>
                        )}
                      </Each>
                    </View>
                  </Card>
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
    </View>
  );
}
