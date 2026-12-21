//! TSX inventory warehouse page: snapshot history, category browsing, search,
//! sorting, paged item cards, snapshot import and authorized material sync.

import {
  Image,
  Scroll,
  Text,
  View,
  computed,
  effect,
  linkedSignal,
  reduceMotion,
  signal,
} from "nsh";
import { Button as BaseButton, Input } from "nsh/base";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  EmptyState,
  Icon,
  PillBadge,
  SegmentedControl,
} from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
  ICON_GEM,
  ICON_PACKAGE,
  ICON_SWORD,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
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
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";
import { openEncyclopediaDetail } from "../encyclopedia/navigation";
import type { LinkRef } from "../encyclopedia/types";
import {
  browseInventory,
  cancelInventoryImport,
  cancelInventorySync,
  commitInventoryImport,
  loadInventoryIcon,
  pickInventoryFile,
  previewInventoryImport,
  readInventoryImport,
  syncInventoryMaterials,
} from "./bridge";
import type {
  InventoryBrowseResponse,
  InventoryCategoryKey,
  InventoryIconRequest,
  InventoryImportMetadata,
  InventoryImportPreviewResponse,
  InventoryNotice,
  InventoryRow,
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

function NoticeBanner(props: { notice: InventoryNotice | null | undefined; testID?: string }) {
  return (
    <If when={props.notice}>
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

/** Fixed-size official item image with a neutral shared placeholder. */
function ItemIcon(props: { icon: InventoryIconRequest | null; testId: string; kind: string }) {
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
    <View
      testID={props.testId}
      style={{
        width: 40,
        height: 40,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <If
        when={cached()}
        else={
          <View
            testID={`${props.testId}-placeholder`}
            style={{
              width: 40,
              height: 40,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: RADIUS_CONTROL,
              backgroundColor: p().control,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Icon markup={kindIcon(props.kind)} color={p().mutedInk} size={20} />
          </View>
        }
      >
        {(path) => (
          <Image
            src={path()}
            testID={`${props.testId}-image`}
            style={{ width: 40, height: 40, borderRadius: RADIUS_CONTROL }}
          />
        )}
      </If>
    </View>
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
          fontWeight: "600",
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
        minHeight: 196,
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
        <ItemIcon icon={row().icon} testId={row().iconTestId} kind={row().kind} />
        <View style={{ flex: 1, minWidth: 0, gap: SPACE_1 }}>
          <View testID={row().titleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: CARD_HEADING,
                fontWeight: "600",
                color: p().ink,
                minWidth: 0,
              }}
            >
              {row().name}
            </Text>
          </View>
          <View testID={row().subtitleTestId} style={{ width: "100%", minWidth: 0 }}>
            <Text
              style={{
                fontSize: BODY,
                color: p().ink,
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
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <PillBadge label={row().tag} tone="neutral" />
        <PillBadge label={row().typeLabel} tone="neutral" />
        <If when={row().rarity > 0}>
          <PillBadge
            label={`${row().rarity} 星`}
            tone={row().rarity >= 5 ? "highlight" : "neutral"}
          />
        </If>
      </View>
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
      <View style={{ flex: 1, minHeight: SPACE_1 }} />
      <If
        when={row().link}
        else={
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            {row().missingText ?? "暂无对应资料"}
          </Text>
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
    </Card>
  );
}

function PagerButtons(props: {
  prevTestID: string;
  nextTestID: string;
  prevLabel: string;
  nextLabel: string;
  hasPrev: boolean;
  hasNext: boolean;
  statusTestID?: string;
  status?: string | null;
  onPrev: () => void;
  onNext: () => void;
}) {
  return (
    <View
      role="navigation"
      accessibilityLabel="分页"
      style={{
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <If when={props.hasPrev}>
        <Button
          testID={props.prevTestID}
          label={props.prevLabel}
          variant="secondary"
          onPress={props.onPrev}
          style={{ minHeight: 32, paddingHorizontal: SPACE_3, paddingVertical: SPACE_1 }}
        />
      </If>
      <If when={props.status != null && props.status !== ""}>
        <Text
          testID={props.statusTestID}
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.status ?? ""}
        </Text>
      </If>
      <If when={props.hasNext}>
        <Button
          testID={props.nextTestID}
          label={props.nextLabel}
          variant="secondary"
          onPress={props.onNext}
          style={{ minHeight: 32, paddingHorizontal: SPACE_3, paddingVertical: SPACE_1 }}
        />
      </If>
    </View>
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
      <Text style={{ fontSize: BODY, color: p().mutedInk }}>
        读取背包快照文件，核对 UID、采集时间、时区与覆盖类别；确认后先备份再写入。
      </Text>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>背包快照文件路径</Text>
        <Input
          testID="inventory-file"
          accessibilityLabel="背包快照文件路径"
          placeholder="背包快照文件路径"
          value={props.path}
          onChange={({ value }) => props.onPathChange(value)}
          style={{
            width: "100%",
            maxWidth: 520,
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
      </View>

      <If when={metadata() && !captured()}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            请输入原始采集时间及其时区。Inventory Kamera 或 GGScanner 的原始文件名可提供本地时间。
          </Text>
          <Input
            testID="inventory-captured-at"
            accessibilityLabel="原始采集时间（含时区）"
            placeholder="2026-10-09T08:00:00+08:00"
            value={props.pending?.timestamp ?? ""}
            onChange={({ value }) => props.onTimestampChange(value)}
            style={{
              width: "100%",
              maxWidth: 360,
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
                <Card
                  testID="inventory-import-preview"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    padding: SPACE_3,
                    gap: SPACE_2,
                    alignItems: "stretch",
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
                </Card>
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
      <CardHeading>米游社材料同步</CardHeading>
      <If
        when={available()}
        else={
          <View testID="inventory-sync-unavailable" style={{ width: "100%", minWidth: 0 }}>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              {props.sync?.unavailableText ??
                "只有浏览 UID 与米游社授权 UID 一致时，才能同步材料。武器和圣遗物仍可从快照独立查看。"}
            </Text>
          </View>
        }
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            {props.sync?.description ??
              "通过当前米游社授权的养成计算器同步角色与武器培养材料，自动备份并保留已有武器与圣遗物记录。"}
          </Text>
          <View testID="inventory-sync-status" style={{ width: "100%", minWidth: 0 }}>
            <If
              when={message()}
              else={
                <Text style={{ fontSize: BODY, color: p().ink }}>
                  {props.syncing ? "正在同步养成材料…" : "尚未同步养成材料。"}
                </Text>
              }
            >
              {(notice) => (
                <AlertBanner
                  tone={toneForNotice(notice().tone)}
                  message={notice().message}
                />
              )}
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

  const selectCategory = (next: string) => {
    category.set(next as InventoryCategoryKey);
    page.set(0);
    if (next === "materials") {
      if (order() === "level") order.set("rarity");
    } else if (order() === "quantity") {
      order.set("rarity");
    }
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
              <Text style={{ fontSize: PAGE_TITLE, color: p().ink }}>背包仓库</Text>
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
            <Button
              testID="inventory-import-toggle"
              label="导入背包快照"
              variant="secondary"
              onPress={() => importOpen.update((open) => !open)}
            />
            <Button
              testID="inventory-sync-toggle"
              label="同步养成材料"
              variant="secondary"
              onPress={() => syncOpen.update((open) => !open)}
            />
          </View>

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
            />
          </If>

          <If
            when={!data()?.available && data()?.error}
            else={
              <If
                when={data()?.uid == null}
                else={
                  <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
                    <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                      <View testID="inventory-heading">
                        <Text
                          style={{
                            fontSize: CARD_HEADING,
                            fontWeight: "600",
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {`UID ${data()?.uid ?? ""} 的背包仓库`}
                        </Text>
                      </View>
                      <Text style={{ fontSize: META, color: p().mutedInk }}>
                        按类别读取最新可用快照；旧快照保留原采集时间与来源。
                      </Text>
                    </View>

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
                          }}
                          onCategory={selectCategory}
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
                        message="下一步：点击「导入背包快照」读取背包快照文件，或在「首页」启动游戏交给内置抓包同步。"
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
                  title="请在账号管理中选择游戏 UID"
                  message="选择游戏 UID 后，才能查看该 UID 的背包仓库快照。"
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
  onToggleHistory: () => void;
  onHistoryPage: (page: number) => void;
  onSelectHistory: (index: number) => void;
  onCategory: (category: string) => void;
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
  const orders = () => data()?.orders ?? [];
  const historyItems = () => history()?.items ?? [];
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={(data()?.historyTotal ?? 0) > 1}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <BaseButton
            testID="inventory-history-toggle"
            accessibilityLabel="背包快照历史"
            expanded={props.historyOpen}
            accessibilityState={{ expanded: props.historyOpen }}
            onPress={props.onToggleHistory}
            style={{
              alignSelf: "flex-start",
              minHeight: 32,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_1,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().card,
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_2,
              transitionProperty: "background-color",
              transitionDuration: motionMs(120),
            }}
            hoverStyle={{ backgroundColor: p().buttonHoverBg }}
            activeStyle={{ backgroundColor: p().buttonPressBg }}
            focusVisibleStyle={focusRing()}
          >
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
              背包快照历史
            </Text>
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {`共 ${data()?.historyTotal ?? 0} 份快照`}
            </Text>
            <Icon
              markup={props.historyOpen ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN}
              color={p().mutedInk}
              size={16}
            />
          </BaseButton>
          <If when={props.historyOpen}>
            <Card
              testID="inventory-history-panel"
              style={{
                width: "100%",
                minWidth: 0,
                padding: SPACE_3,
                gap: SPACE_2,
                alignItems: "stretch",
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
                <PagerButtons
                  prevTestID="inventory-history-prev"
                  nextTestID="inventory-history-next"
                  prevLabel="上一页快照"
                  nextLabel="下一页快照"
                  hasPrev={(history()?.page ?? 0) > 0}
                  hasNext={(history()?.page ?? 0) + 1 < (history()?.pageCount ?? 1)}
                  statusTestID="inventory-history-status"
                  status={history()?.status ?? null}
                  onPrev={() => props.onHistoryPage(Math.max(0, (history()?.page ?? 1) - 1))}
                  onNext={() => props.onHistoryPage((history()?.page ?? 0) + 1)}
                />
              </If>
            </Card>
          </If>
        </View>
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
        <SegmentedControl
          label="背包分类"
          testID="inventory-category"
          value={props.category}
          options={CATEGORY_OPTIONS}
          onChange={props.onCategory}
        />
        <View
          role="tablist"
          accessibilityLabel="背包排序"
          style={{
            alignSelf: "flex-start",
            flexDirection: "row",
            alignItems: "center",
            gap: 2,
            padding: 2,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: p().border,
            backgroundColor: p().control,
          }}
        >
          <Each of={orders()} key={(option) => option.key}>
            {(option) => (
              <BaseButton
                testID={option().testId}
                role="tab"
                selected={props.order === option().key}
                accessibilityLabel={option().label}
                accessibilityState={{ selected: props.order === option().key }}
                onPress={() => props.onOrder(option().key)}
                style={{
                  minHeight: 28,
                  paddingHorizontal: SPACE_3,
                  paddingVertical: SPACE_1,
                  borderRadius: RADIUS_INNER,
                }}
                selectedStyle={{ backgroundColor: p().navActiveBg }}
                hoverStyle={{ backgroundColor: p().controlHoverBg }}
                focusVisibleStyle={focusRing()}
              >
                <Text
                  style={{
                    fontSize: BODY,
                    fontWeight: props.order === option().key ? "600" : "400",
                    color: props.order === option().key ? p().navActiveInk : p().bodyInk,
                  }}
                >
                  {option().label}
                </Text>
              </BaseButton>
            )}
          </Each>
        </View>
      </View>

      <Input
        testID="inventory-search"
        accessibilityLabel="查找背包物品"
        placeholder="按名称、类型或品质查找"
        value={props.query}
        onChange={({ value }) => props.onQuery(value)}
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
              gap: SPACE_3,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().card,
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
                style={{ minHeight: 32, paddingHorizontal: SPACE_3, paddingVertical: SPACE_1 }}
              />
            </If>
          </View>
        )}
      </If>

      <If when={data()?.error != null && status() != null}>
        <AlertBanner tone="danger" message={data()?.error ?? "无法读取背包快照"} />
      </If>

      <If when={data()?.emptyKind != null}>
        <EmptyState
          testID={data()?.emptyKind === "no-match" ? "inventory-empty-filter" : "inventory-empty-category"}
          title={data()?.emptyTitle ?? ""}
          message={data()?.emptyMessage ?? ""}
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
          testID="inventory-list"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: `repeat(${Math.max(1, props.columns)}, minmax(0, 1fr))`,
            gap: SPACE_3,
          }}
        >
          <Each of={rows()} key={(row) => `${row.kind}-${row.key}-${row.index}`}>
            {(row) => <ItemCard row={row()} onOpenDetail={props.onOpenDetail} />}
          </Each>
        </View>
        <PagerButtons
          prevTestID="inventory-page-prev"
          nextTestID="inventory-page-next"
          prevLabel="上一页背包"
          nextLabel="下一页背包"
          hasPrev={(data()?.page ?? 0) > 0}
          hasNext={(data()?.page ?? 0) + 1 < (data()?.pageCount ?? 1)}
          onPrev={() => props.onPage(Math.max(0, (data()?.page ?? 1) - 1))}
          onNext={() => props.onPage((data()?.page ?? 0) + 1)}
        />
      </If>
    </View>
  );
}
