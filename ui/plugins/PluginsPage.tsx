//! TSX plugin management page: scheme A v3 split console with grouped list,
//! neutral injection master bar and three-tab inspector.

import type { ViewRef } from "nsh";
import {
  Scroll,
  Text,
  View,
  effect,
  lifecycle,
  signal,
  windowSize,
} from "nsh";
import { Button as BaseButton } from "nsh/base";
import {
  NativePlugins,
  type InstalledPluginSnapshot,
  type PluginsSnapshot,
} from "genshin-go/native";
import {
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  Icon,
  ICON_SMALL,
  LoadingNote,
  NoticeBanner,
  PageHeader,
  PageTabs,
  PillBadge,
  Popover,
  SegmentedControl,
  ToggleSwitch,
  focusRing,
  type NoticeValue,
} from "../design/components";
import {
  ICON_CHECK,
  ICON_FOLDER,
  ICON_INFO,
  ICON_REFRESH,
  ICON_TRASH,
} from "../design/icons";
import {
  CONTENT_WIDE_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_5,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import {
  BODY,
  CARD_HEADING,
  CONTROL,
  DETAIL_TITLE,
  META,
} from "../design/typography";
import { pushNotification } from "../shell/notifications";
import {
  AcquirePluginsDialog,
  type AcquirePluginActions,
} from "./AcquirePluginsDialog";
import {
  formatSize,
  formatVersion,
  PluginInfoTab,
  PluginLoadLogTab,
  SettingsPanel,
  sourceLabel,
  type PluginBuiltin,
  type PluginItem,
} from "./parts";

type FilterKey = "all" | "enabled" | "disabled" | "configurable" | "attention";
type InspectorTab = "config" | "info" | "log";

const FILTER_OPTIONS: readonly { value: FilterKey; label: string }[] = [
  { value: "all", label: "全部" },
  { value: "enabled", label: "已启用" },
  { value: "disabled", label: "已停用" },
  { value: "configurable", label: "可配置" },
  { value: "attention", label: "需注意" },
];

const INSPECTOR_TABS = [
  { value: "config", label: "参数配置" },
  { value: "info", label: "权限与信息" },
  { value: "log", label: "加载日志" },
] as const;

interface Receipt {
  title: string;
  message: string;
}

interface PluginsActions {
  openFolder: () => void;
  rescan: () => void;
  requestMaster: (enabled: boolean) => void;
  confirmEnable: () => void;
  requestDisableBuiltin: () => void;
  confirmDisableBuiltin: () => void;
  togglePlugin: (plugin: PluginItem) => void;
  requestDelete: (plugin: PluginItem) => void;
  cancelDelete: () => void;
  confirmDelete: () => void;
  updateSetting: (dirName: string, section: string, value: string) => void;
  openAcquire: () => void;
  requestUrlInstall: () => void;
  confirmUrlInstall: () => void;
  acquire: AcquirePluginActions;
}

function pluginMatchesFilter(plugin: PluginItem, filter: FilterKey): boolean {
  switch (filter) {
    case "enabled":
      return plugin.enabled;
    case "disabled":
      return !plugin.enabled;
    case "configurable":
      return plugin.hasSettings;
    case "attention":
      return plugin.needsAttention;
    default:
      return true;
  }
}

function builtinMatchesFilter(builtin: PluginBuiltin, filter: FilterKey): boolean {
  switch (filter) {
    case "enabled":
      return builtin.enabled;
    case "disabled":
      return !builtin.enabled;
    case "attention":
      return builtin.needsAttention;
    case "all":
      return true;
    default:
      return false;
  }
}

function visiblePlugins(snap: PluginsSnapshot, filter: FilterKey): PluginItem[] {
  return snap.plugins.filter((plugin) => pluginMatchesFilter(plugin, filter));
}

function activeSelection(
  snap: PluginsSnapshot,
  selectedKey: string,
  filter: FilterKey,
): { builtin: boolean; plugin: PluginItem | null } {
  const plugins = visiblePlugins(snap, filter);
  const builtinVisible = builtinMatchesFilter(snap.builtin, filter);
  const current = snap.plugins.find((plugin) => plugin.dirName === selectedKey);
  if (selectedKey === "builtin" || !current) {
    if (builtinVisible) return { builtin: true, plugin: null };
    return { builtin: false, plugin: plugins[0] ?? null };
  }
  if (plugins.some((plugin) => plugin.dirName === current.dirName)) {
    return { builtin: false, plugin: current };
  }
  const fallback = plugins[0] ?? null;
  if (fallback) return { builtin: false, plugin: fallback };
  if (builtinVisible && filter === "all") {
    return { builtin: true, plugin: null };
  }
  return { builtin: false, plugin: null };
}

function receiptTone(tone: string): Tone {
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

function statusTitle(message: string): string {
  if (message.includes("删除")) return "删除插件";
  if (message.includes("扫描")) return "重新扫描";
  if (message.includes("目录")) return "插件目录";
  return "插件管理";
}

function pageAlert(state: PluginsSnapshot): NoticeValue | null {
  if (
    state.status &&
    (state.status.tone === "warning" || state.status.tone === "danger")
  ) {
    return state.status;
  }
  if (state.builtin.proxyState === "version_mismatch") {
    return { tone: "warning", message: "代理版本不匹配，请更新游戏内代理。" };
  }
  if (state.builtin.proxyState === "agent_stopped") {
    return { tone: "warning", message: "第一方游戏内代理已停用。" };
  }
  return null;
}

function loadCount(state: PluginsSnapshot): number {
  if (!state.injectionEnabled) return 0;
  const builtin = state.builtin.enabled ? 1 : 0;
  const plugins = state.plugins.filter((plugin) => plugin.enabled).length;
  return builtin + plugins;
}

function ListRow(props: {
  rowTestID: string;
  orderTestID: string;
  nameTestID?: string;
  switchTestID: string;
  name: string;
  meta: string;
  order: number | null;
  enabled: boolean;
  selected: boolean;
  masterEnabled: boolean;
  switchRef?: (node: ViewRef | null) => void;
  onSelect: () => void;
  onToggle: () => void;
  switchLabel: string;
}) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <BaseButton
        testID={props.rowTestID}
        role="option"
        selected={props.selected}
        accessibilityLabel={`${props.order ? `#${props.order} ` : ""}${props.name} ${props.enabled ? "已启用" : "已停用"}`}
        accessibilityState={{ selected: props.selected }}
        onPress={props.onSelect}
        style={{
          flex: 1,
          minWidth: 0,
          paddingHorizontal: SPACE_2,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          backgroundColor: props.selected ? p().navActiveBg : "transparent",
          flexDirection: "column",
          alignItems: "stretch",
          gap: 2,
        }}
        hoverStyle={{
          backgroundColor: props.selected ? p().navActiveBg : p().navHoverBg,
        }}
        activeStyle={{
          backgroundColor: props.selected ? p().navActiveBg : p().buttonPressBg,
        }}
        focusVisibleStyle={focusRing()}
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
          <Text
            testID={props.orderTestID}
            style={{
              flexShrink: 0,
              fontSize: META,
              fontWeight: "600",
              color: props.selected ? p().navActiveInk : p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.order ? `#${props.order}` : "—"}
          </Text>
          <Text
            testID={props.nameTestID}
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: CONTROL,
              fontWeight: "600",
              color: props.selected ? p().navActiveInk : p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {props.name}
          </Text>
          <If when={props.enabled}>
            <View
              testID={`${props.rowTestID}-enabled-mark`}
              style={{ flexShrink: 0, width: 14, height: 14, alignItems: "center", justifyContent: "center" }}
            >
              <Icon markup={ICON_CHECK} color={p().positiveBadgeInk} size={ICON_SMALL} />
            </View>
          </If>
        </View>
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: props.selected ? p().navActiveInk : p().mutedInk,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {props.meta}
        </Text>
      </BaseButton>
      <ToggleSwitch
        compact
        testID={props.switchTestID}
        controlRef={props.switchRef}
        label={props.switchLabel}
        checked={props.enabled}
        disabled={!props.masterEnabled}
        neutralWhenDisabled
        onChange={props.onToggle}
      />
    </View>
  );
}

export function PluginsPage(props: { active: () => boolean; collapsed: boolean }) {
  const snapshot = signal<PluginsSnapshot | null>(null);
  const enableConfirm = signal(false);
  const disableBuiltinConfirm = signal(false);
  const deleteTarget = signal<InstalledPluginSnapshot | null>(null);
  const lastDeleteDir = signal("");
  const acquireOpen = signal(false);
  const urlConfirmOpen = signal(false);
  const urlDraft = signal("");
  const localDraft = signal("");
  const draftsReady = signal(false);
  const lastPickedLocal = signal("");
  const selectedKey = signal("");
  const selectedTab = signal<InspectorTab>("config");
  const filter = signal<FilterKey>("all");
  const riskOpen = signal(false);
  const riskAnchor = signal<ViewRef | null>(null);
  const masterRef = signal<ViewRef | null>(null);
  const builtinToggleRef = signal<ViewRef | null>(null);
  const urlInstallRef = signal<ViewRef | null>(null);
  const deleteRefs = new Map<string, ViewRef | null>();

  let previousSnapshot: PluginsSnapshot | null = null;
  let settingReceiptTimer: ReturnType<typeof setTimeout> | null = null;
  let loadedSettingsFor: string | null = null;

  const reportChanges = (previous: PluginsSnapshot, next: PluginsSnapshot) => {
    if (next.status && next.status.message !== previous.status?.message) {
      pushNotification({
        tone: receiptTone(next.status.tone),
        title: statusTitle(next.status.message),
        message: next.status.message,
        source: "plugins",
        testID: "plugins-receipt-status",
      });
    }
    if (
      next.acquireNotice &&
      next.acquireNotice.message !== previous.acquireNotice?.message
    ) {
      pushNotification({
        tone: receiptTone(next.acquireNotice.tone),
        title: "插件安装",
        message: next.acquireNotice.message,
        source: "plugins",
        testID: "plugins-receipt-acquire",
      });
    }
  };

  const apply = (next: PluginsSnapshot) => {
    const current = snapshot();
    if (current && next.revision < current.revision) return;
    snapshot.set(next);
    if (!draftsReady()) {
      draftsReady.set(true);
      urlDraft.set(next.acquireUrl);
      localDraft.set(next.acquireLocal);
      lastPickedLocal.set(next.acquireLocal);
    } else if (next.acquireLocal !== lastPickedLocal()) {
      lastPickedLocal.set(next.acquireLocal);
      localDraft.set(next.acquireLocal);
    }
    const key = selectedKey();
    if (
      key.length === 0 ||
      (key !== "builtin" && !next.plugins.some((plugin) => plugin.dirName === key))
    ) {
      const nextKey = next.plugins[0]?.dirName ?? "builtin";
      selectedKey.set(nextKey);
      if (nextKey === "builtin" && selectedTab() === "config") {
        selectedTab.set("info");
      }
    }
    const previous = previousSnapshot;
    if (previous) reportChanges(previous, next);
    previousSnapshot = next;
  };

  const run = (
    action: Promise<PluginsSnapshot>,
    receipt?: Receipt | ((next: PluginsSnapshot) => Receipt | null),
  ) => {
    action
      .then((next) => {
        const beforeStatus = snapshot()?.status?.message ?? null;
        apply(next);
        if (!receipt) return;
        const failed =
          next.status != null &&
          next.status.message !== beforeStatus &&
          (next.status.tone === "danger" || next.status.tone === "warning");
        if (failed) return;
        const resolved = typeof receipt === "function" ? receipt(next) : receipt;
        if (resolved) {
          pushNotification({
            tone: "accent",
            title: resolved.title,
            message: resolved.message,
            source: "plugins",
            testID: "plugins-receipt",
          });
        }
      })
      .catch(() => {});
  };

  const scheduleSettingReceipt = () => {
    if (settingReceiptTimer != null) clearTimeout(settingReceiptTimer);
    settingReceiptTimer = setTimeout(() => {
      settingReceiptTimer = null;
      pushNotification({
        tone: "accent",
        title: "参数保存",
        message: "已保存插件参数",
        source: "plugins",
        testID: "plugins-receipt-setting",
      });
    }, 320);
  };

  const updateSetting = (dirName: string, section: string, value: string) => {
    NativePlugins.updatePluginSetting(dirName, section, value)
      .then((next) => {
        const beforeStatus = snapshot()?.status?.message ?? null;
        apply(next);
        const failed =
          next.status != null &&
          next.status.message !== beforeStatus &&
          (next.status.tone === "danger" || next.status.tone === "warning");
        if (!failed) scheduleSettingReceipt();
      })
      .catch(() => {});
  };

  const actions: PluginsActions = {
    openFolder: () =>
      run(NativePlugins.openFolder(), {
        title: "插件目录",
        message: "已打开插件文件夹",
      }),
    rescan: () =>
      run(NativePlugins.refresh(), {
        title: "重新扫描",
        message: "已重新扫描插件目录",
      }),
    requestMaster: (enabled) => {
      if (enabled) {
        enableConfirm.set(true);
      } else {
        loadedSettingsFor = null;
        run(NativePlugins.setInjectionEnabled(false), {
          title: "插件注入",
          message: "已关闭插件注入",
        });
      }
    },
    confirmEnable: () => {
      enableConfirm.set(false);
      loadedSettingsFor = null;
      run(NativePlugins.setInjectionEnabled(true), {
        title: "插件注入",
        message: "已开启插件注入",
      });
    },
    requestDisableBuiltin: () => disableBuiltinConfirm.set(true),
    confirmDisableBuiltin: () => {
      const builtin = snapshot()?.builtin;
      disableBuiltinConfirm.set(false);
      if (!builtin) return;
      run(NativePlugins.togglePlugin(builtin.dirName), {
        title: "插件开关",
        message: `已停用「${builtin.name}」`,
      });
    },
    togglePlugin: (plugin) => {
      const nextEnabled = !plugin.enabled;
      run(NativePlugins.togglePlugin(plugin.dirName), {
        title: "插件开关",
        message: `${nextEnabled ? "已启用" : "已停用"}「${plugin.name}」`,
      });
    },
    requestDelete: (plugin) => {
      lastDeleteDir.set(plugin.dirName);
      deleteTarget.set(plugin);
    },
    cancelDelete: () => deleteTarget.set(null),
    confirmDelete: () => {
      const target = deleteTarget();
      deleteTarget.set(null);
      if (!target) return;
      const remaining = (snapshot()?.plugins ?? []).filter(
        (plugin) => plugin.dirName !== target.dirName,
      );
      if (selectedKey() === target.dirName) {
        selectedKey.set(remaining[0]?.dirName ?? "builtin");
      }
      run(NativePlugins.deletePlugin(target.dirName), {
        title: "删除插件",
        message: `已删除「${target.name}」`,
      });
    },
    updateSetting,
    openAcquire: () => {
      acquireOpen.set(true);
      run(NativePlugins.openGetPlugins());
    },
    requestUrlInstall: () => urlConfirmOpen.set(true),
    confirmUrlInstall: () => {
      urlConfirmOpen.set(false);
      run(NativePlugins.installFromUrl(urlDraft()));
    },
    acquire: {
      reloadCatalog: () => run(NativePlugins.reloadCatalog()),
      installAsset: (index) => run(NativePlugins.installCatalogAsset(index)),
      requestInstallUrl: () => actions.requestUrlInstall(),
      installLocal: (source) => run(NativePlugins.installFromLocal(source)),
      pickLocal: () => run(NativePlugins.pickLocalArchive()),
      close: () => {
        acquireOpen.set(false);
        urlConfirmOpen.set(false);
        run(NativePlugins.closeGetPlugins());
      },
    },
  };

  effect(() => {
    let active = true;
    let delivered = false;
    NativePlugins.subscribe((next) => {
      delivered = true;
      if (active) apply(next);
    })
      .then((initial) => {
        if (active && !delivered) apply(initial);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  });

  effect(() => {
    if (props.active() && lifecycle() === "active") {
      run(NativePlugins.refresh());
    }
  });

  effect(() => {
    const snap = snapshot();
    if (!snap) return;
    const active = activeSelection(snap, selectedKey(), filter());
    const dirName = active.builtin ? null : active.plugin?.dirName ?? null;
    if (!dirName) {
      loadedSettingsFor = null;
      return;
    }
    if (loadedSettingsFor !== dirName) {
      loadedSettingsFor = dirName;
      run(NativePlugins.loadPluginSettings(dirName));
    }
  });

  const activeState = (snap: PluginsSnapshot) =>
    activeSelection(snap, selectedKey(), filter());

  const toggleBuiltin = (snap: PluginsSnapshot) => {
    if (snap.builtin.enabled) {
      actions.requestDisableBuiltin();
    } else {
      run(NativePlugins.togglePlugin(snap.builtin.dirName), {
        title: "插件开关",
        message: `已启用「${snap.builtin.name}」`,
      });
    }
  };

  const selectItem = (key: string) => {
    selectedKey.set(key);
    if (key === "builtin") {
      selectedTab.set("info");
    } else if (selectedTab() === "info") {
      selectedTab.set("config");
    }
  };

  return (
    <View style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}>
      <If
        when={snapshot()}
        else={
          <Scroll
            testID="launcher-plugins-scroll"
            style={{ flex: 1, minHeight: 0, minWidth: 0 }}
            contentStyle={{ alignItems: "center" }}
          >
            <View
              testID="launcher-page-shell"
              style={{
                width: "100%",
                maxWidth: CONTENT_WIDE_MAX_WIDTH,
                minWidth: 0,
                padding: SPACE_7,
                gap: SPACE_3,
              }}
            >
              <PageHeader title="插件管理" />
              <LoadingNote testID="plugins-loading" label="正在读取插件状态…" />
            </View>
          </Scroll>
        }
      >
        {(state) => {
          const sidebarWidth = () =>
            props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH;
          const contentWidth = () =>
            Math.min(
              windowSize().width - sidebarWidth() - 1,
              CONTENT_WIDE_MAX_WIDTH,
            );
          const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
          const stacked = () => contentWidth() < 940;
          const current = () => activeState(state());
          const matchedPlugins = () => visiblePlugins(state(), filter());
          const matchedBuiltin = () => builtinMatchesFilter(state().builtin, filter());
          const noMatches = () => {
            const active = current();
            return !active.builtin && active.plugin === null;
          };
          const activePlugin = () => current().plugin;
          const activeBuiltin = () => current().builtin;
          const panelFor = (dirName: string) =>
            state().settingsPanels.find((panel) => panel.dirName === dirName) ?? null;
          const alert = () => pageAlert(state());
          return (
            <>
              <Scroll
                testID="launcher-plugins-scroll"
                style={{ flex: 1, minHeight: 0, minWidth: 0 }}
                contentStyle={{ alignItems: "center" }}
              >
                <View
                  testID="launcher-page-shell"
                  style={{
                    width: "100%",
                    maxWidth: CONTENT_WIDE_MAX_WIDTH,
                    minWidth: 0,
                    padding: narrow() ? SPACE_3 : SPACE_7,
                    gap: SPACE_3,
                  }}
                >
                  <PageHeader
                    title="插件管理"
                    actions={
                      <>
                        <Button
                          testID="plugins-rescan"
                          label="重新扫描"
                          variant="outline"
                          icon={ICON_REFRESH}
                          onPress={actions.rescan}
                        />
                        <Button
                          testID="plugins-open-folder"
                          label="打开文件夹"
                          variant="outline"
                          icon={ICON_FOLDER}
                          onPress={actions.openFolder}
                        />
                        <Button
                          testID="plugins-get"
                          label="获取插件"
                          variant="primary"
                          onPress={actions.openAcquire}
                        />
                      </>
                    }
                  />

                  <Card
                    testID="plugins-master-bar"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      paddingHorizontal: SPACE_4,
                      paddingVertical: SPACE_3,
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: SPACE_3,
                    }}
                  >
                    <View
                      style={{
                        flexDirection: "row",
                        flexWrap: "wrap",
                        alignItems: "center",
                        gap: SPACE_2,
                      }}
                    >
                      <ToggleSwitch
                        testID="plugins-injection-switch"
                        controlRef={(node) => masterRef.set(node)}
                        label="启用注入"
                        checked={state().injectionEnabled}
                        onChange={(checked) => actions.requestMaster(checked)}
                      />
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "500",
                          color: p().ink,
                        }}
                      >
                        插件注入
                      </Text>
                    </View>
                    <View
                      style={{
                        flexDirection: "row",
                        flexWrap: "wrap",
                        alignItems: "center",
                        gap: SPACE_5,
                      }}
                    >
                      <View style={{ gap: 2 }}>
                        <Text style={{ fontSize: META, color: p().mutedInk }}>
                          下次启动加载
                        </Text>
                        <Text
                          testID="plugins-load-count"
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {`${loadCount(state())} 项`}
                        </Text>
                      </View>
                      <View style={{ gap: 2 }}>
                        <Text style={{ fontSize: META, color: p().mutedInk }}>
                          代理状态
                        </Text>
                        <Text
                          testID="plugins-proxy-state-bar"
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                          }}
                        >
                          {state().builtin.stateLabel}
                        </Text>
                      </View>
                      <View style={{ gap: 2 }}>
                        <Text style={{ fontSize: META, color: p().mutedInk }}>
                          第三方插件
                        </Text>
                        <Text
                          testID="plugins-third-party-count"
                          style={{
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                            fontVariant: ["tabular-nums"],
                          }}
                        >
                          {`${state().plugins.length} 项`}
                        </Text>
                      </View>
                    </View>
                    <Button
                      testID="plugins-risk-link"
                      label="风险说明"
                      variant="ghost"
                      icon={ICON_INFO}
                      expanded={riskOpen()}
                      controlRef={(node) => riskAnchor.set(node)}
                      onPress={() => riskOpen.update((open) => !open)}
                      style={{
                        minHeight: 28,
                        paddingHorizontal: SPACE_2,
                        paddingVertical: SPACE_1,
                      }}
                    />
                  </Card>
                  <Popover
                    open={riskOpen()}
                    onOpenChange={riskOpen.set}
                    anchor={riskAnchor()}
                    label="风险说明"
                    testID="plugins-risk-popover"
                    placement="bottom"
                    align="end"
                    width={340}
                  >
                    <Text
                      style={{
                        width: "100%",
                        minWidth: 0,
                        fontSize: BODY,
                        color: p().bodyInk,
                      }}
                    >
                      注入第三方插件需要管理员权限，可能触发反作弊检测或带来账号风险。
                    </Text>
                  </Popover>

                  <If when={alert()}>
                    <NoticeBanner testID="plugins-alert" notice={alert()} />
                  </If>

                  <View
                    testID="plugins-management-area"
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: stacked() ? "column" : "row",
                      alignItems: "flex-start",
                      gap: SPACE_4,
                    }}
                  >
                    <Card
                      testID="plugins-list-panel"
                      style={{
                        width: stacked() ? "100%" : 360,
                        minWidth: 0,
                        flexShrink: 0,
                        padding: SPACE_3,
                        gap: SPACE_3,
                        alignItems: "stretch",
                      }}
                    >
                      <CardHeading testID="plugins-list-heading">插件列表</CardHeading>
                      <SegmentedControl
                        label="插件状态筛选"
                        testID="plugins-filter"
                        fullWidth
                        value={filter()}
                        options={FILTER_OPTIONS}
                        onChange={(value) => filter.set(value as FilterKey)}
                      />
                      <View
                        role="listbox"
                        accessibilityLabel="插件列表"
                        style={{
                          width: "100%",
                          minWidth: 0,
                          gap: SPACE_3,
                        }}
                      >
                        <If when={matchedBuiltin()}>
                          <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                            <Text
                              role="header"
                              accessibilityLevel={3}
                              style={{
                                paddingHorizontal: SPACE_2,
                                fontSize: META,
                                fontWeight: "600",
                                color: p().mutedInk,
                              }}
                            >
                              第一方内置代理
                            </Text>
                            <ListRow
                              rowTestID="plugin-row-GenshinGoAgent"
                              orderTestID="plugin-load-order-GenshinGoAgent"
                              nameTestID="plugins-builtin-agent-name"
                              switchTestID="plugin-toggle-GenshinGoAgent"
                              name={state().builtin.name}
                              meta={[
                                formatVersion(state().builtin.version),
                                "内置",
                                state().builtin.stateLabel,
                              ].join(" · ")}
                              order={state().builtin.loadOrder ?? null}
                              enabled={state().builtin.enabled}
                              selected={activeBuiltin()}
                              masterEnabled={state().injectionEnabled}
                              switchRef={(node) => builtinToggleRef.set(node)}
                              onSelect={() => selectItem("builtin")}
                              onToggle={() => toggleBuiltin(state())}
                              switchLabel={`启用插件：${state().builtin.name}`}
                            />
                          </View>
                        </If>
                        <If
                          when={
                            state().plugins.length === 0 &&
                            filter() === "all"
                          }
                        >
                          <View
                            testID="plugins-empty-state"
                            style={{
                              width: "100%",
                              minWidth: 0,
                              padding: SPACE_4,
                              gap: SPACE_3,
                              alignItems: "flex-start",
                            }}
                          >
                            <Text
                              role="header"
                              accessibilityLevel={3}
                              style={{
                                fontSize: CARD_HEADING,
                                fontWeight: "600",
                                color: p().ink,
                              }}
                            >
                              尚未安装游戏插件
                            </Text>
                            <Button
                              testID="plugins-empty-cta"
                              label="获取插件"
                              variant="outline"
                              onPress={actions.openAcquire}
                            />
                          </View>
                        </If>
                        <If when={matchedPlugins().length > 0}>
                          <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                            <Text
                              role="header"
                              accessibilityLevel={3}
                              style={{
                                paddingHorizontal: SPACE_2,
                                fontSize: META,
                                fontWeight: "600",
                                color: p().mutedInk,
                              }}
                            >
                              已安装插件
                            </Text>
                            <Each
                              of={matchedPlugins()}
                              key={(plugin) => plugin.dirName}
                            >
                              {(plugin) => (
                                <ListRow
                                  rowTestID={`plugin-row-${plugin().dirName}`}
                                  orderTestID={`plugin-load-order-${plugin().dirName}`}
                                  nameTestID={`plugin-title-${plugin().dirName}`}
                                  switchTestID={`plugin-toggle-${plugin().dirName}`}
                                  name={plugin().name}
                                  meta={[
                                    plugin().version
                                      ? formatVersion(plugin().version ?? "")
                                      : null,
                                    plugin().developer ?? null,
                                    sourceLabel(plugin().source),
                                    plugin().updateAvailable ? "可更新" : null,
                                  ]
                                    .filter((part) => part != null && part !== "")
                                    .join(" · ")}
                                  order={plugin().loadOrder ?? null}
                                  enabled={plugin().enabled}
                                  selected={
                                    !activeBuiltin() &&
                                    activePlugin()?.dirName === plugin().dirName
                                  }
                                  masterEnabled={state().injectionEnabled}
                                  onSelect={() => selectItem(plugin().dirName)}
                                  onToggle={() => actions.togglePlugin(plugin())}
                                  switchLabel={`启用插件：${plugin().name}`}
                                />
                              )}
                            </Each>
                          </View>
                        </If>
                      </View>
                    </Card>

                    <Card
                      testID="plugins-inspector"
                      style={{
                        flex: stacked() ? undefined : 1,
                        width: stacked() ? "100%" : undefined,
                        minWidth: 0,
                        padding: SPACE_4,
                        gap: SPACE_3,
                        alignItems: "stretch",
                      }}
                    >
                      <If
                        when={noMatches()}
                        else={
                          <>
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
                                  minWidth: 200,
                                  gap: SPACE_1,
                                }}
                              >
                                <View
                                  style={{
                                    width: "100%",
                                    minWidth: 0,
                                    flexDirection: "row",
                                    flexWrap: "wrap",
                                    alignItems: "baseline",
                                    gap: SPACE_2,
                                  }}
                                >
                                  <Text
                                    testID="plugin-inspector-order"
                                    style={{
                                      fontSize: META,
                                      fontWeight: "600",
                                      color: p().mutedInk,
                                      fontVariant: ["tabular-nums"],
                                    }}
                                  >
                                    {activeBuiltin()
                                      ? state().builtin.loadOrder
                                        ? `#${state().builtin.loadOrder}`
                                        : "—"
                                      : activePlugin()?.loadOrder
                                        ? `#${activePlugin()?.loadOrder}`
                                        : "—"}
                                  </Text>
                                  <Text
                                    testID="plugin-inspector-name"
                                    role="header"
                                    accessibilityLevel={2}
                                    style={{
                                      flex: 1,
                                      minWidth: 0,
                                      fontSize: DETAIL_TITLE,
                                      fontWeight: "600",
                                      color: p().ink,
                                    }}
                                  >
                                    {activeBuiltin()
                                      ? state().builtin.name
                                      : activePlugin()?.name ?? ""}
                                  </Text>
                                  <If when={activeBuiltin()}>
                                    <Text
                                      testID="plugin-inspector-builtin-tag"
                                      style={{
                                        fontSize: META,
                                        color: p().mutedInk,
                                      }}
                                    >
                                      内置
                                    </Text>
                                  </If>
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
                                  <If when={activeBuiltin()}>
                                    <>
                                      <Text
                                        style={{
                                          fontSize: META,
                                          color: p().mutedInk,
                                          fontVariant: ["tabular-nums"],
                                        }}
                                      >
                                        {formatVersion(state().builtin.version)}
                                      </Text>
                                      <Text
                                        testID="plugin-inspector-source"
                                        style={{
                                          fontSize: META,
                                          color: p().mutedInk,
                                        }}
                                      >
                                        第一方内置
                                      </Text>
                                    </>
                                  </If>
                                  <If when={activePlugin()}>
                                    {(plugin) => (
                                      <>
                                        <If when={plugin().version}>
                                          <Text
                                            testID="plugin-inspector-version"
                                            style={{
                                              fontSize: META,
                                              color: p().mutedInk,
                                              fontVariant: ["tabular-nums"],
                                            }}
                                          >
                                            {formatVersion(plugin().version ?? "")}
                                          </Text>
                                        </If>
                                        <If when={plugin().developer}>
                                          <Text
                                            testID="plugin-inspector-developer"
                                            style={{
                                              fontSize: META,
                                              color: p().mutedInk,
                                            }}
                                          >
                                            {plugin().developer ?? ""}
                                          </Text>
                                        </If>
                                        <Text
                                          testID="plugin-inspector-source"
                                          style={{
                                            fontSize: META,
                                            color: p().mutedInk,
                                          }}
                                        >
                                          {sourceLabel(plugin().source)}
                                        </Text>
                                        <If when={plugin().updateAvailable}>
                                          <PillBadge
                                            testID="plugin-inspector-update"
                                            label="可更新"
                                            tone="accent"
                                          />
                                        </If>
                                      </>
                                    )}
                                  </If>
                                </View>
                              </View>
                              <If when={activePlugin()}>
                                {(plugin) => (
                                  <View
                                    style={{
                                      flexDirection: "row",
                                      flexWrap: "wrap",
                                      alignItems: "center",
                                      gap: SPACE_2,
                                    }}
                                  >
                                    <Button
                                      testID={`plugin-delete-${plugin().dirName}`}
                                      label="删除"
                                      icon={ICON_TRASH}
                                      variant="dangerQuiet"
                                      accessibilityLabel={`删除插件：${plugin().name}`}
                                      controlRef={(node) => {
                                        deleteRefs.set(plugin().dirName, node);
                                      }}
                                      onPress={() => actions.requestDelete(plugin())}
                                    />
                                  </View>
                                )}
                              </If>
                            </View>

                            <PageTabs
                              label="插件检查器"
                              testIDPrefix="plugin-inspector-tab"
                              value={selectedTab()}
                              options={INSPECTOR_TABS}
                              onChange={(value) =>
                                selectedTab.set(value as InspectorTab)
                              }
                            />

                            <If when={selectedTab() === "config"}>
                              <If
                                when={activePlugin()}
                                else={
                                  <View
                                    testID="plugin-settings-panel-GenshinGoAgent"
                                    style={{ width: "100%", minWidth: 0 }}
                                  >
                                    <Text
                                      style={{
                                        fontSize: BODY,
                                        color: p().mutedInk,
                                      }}
                                    >
                                      该内置代理未声明可配置参数
                                    </Text>
                                  </View>
                                }
                              >
                                {(plugin) => {
                                  const panel = () => panelFor(plugin().dirName);
                                  return (
                                    <If
                                      when={panel()}
                                      else={
                                        <Text
                                          testID="plugin-settings-loading"
                                          style={{
                                            fontSize: BODY,
                                            color: p().mutedInk,
                                          }}
                                        >
                                          正在读取插件配置…
                                        </Text>
                                      }
                                    >
                                      <SettingsPanel
                                        dir={plugin().dirName}
                                        entries={() => panel()?.entries ?? []}
                                        onCommit={(section, value) =>
                                          actions.updateSetting(
                                            plugin().dirName,
                                            section,
                                            value,
                                          )
                                        }
                                      />
                                    </If>
                                  );
                                }}
                              </If>
                            </If>
                            <If when={selectedTab() === "info"}>
                              <PluginInfoTab
                                builtin={state().builtin}
                                builtinSelected={activeBuiltin()}
                                plugin={activePlugin()}
                              />
                            </If>
                            <If when={selectedTab() === "log"}>
                              <PluginLoadLogTab
                                log={() => state().loadLog ?? null}
                                skipped={() => state().skippedDirs}
                              />
                            </If>
                          </>
                        }
                      >
                        <View
                          testID="plugins-filter-empty"
                          style={{
                            width: "100%",
                            minWidth: 0,
                            paddingVertical: SPACE_7,
                            alignItems: "center",
                            gap: SPACE_3,
                          }}
                        >
                          <Text
                            role="header"
                            accessibilityLevel={2}
                            style={{
                              fontSize: CARD_HEADING,
                              fontWeight: "600",
                              color: p().ink,
                            }}
                          >
                            没有匹配的插件
                          </Text>
                          <Button
                            testID="plugins-filter-reset"
                            label="重置筛选"
                            variant="outline"
                            onPress={() => filter.set("all")}
                          />
                        </View>
                      </If>
                    </Card>
                  </View>
                </View>
              </Scroll>

              <ConfirmDialog
                open={enableConfirm()}
                title="开启插件注入？"
                description="注入插件需要管理员权限，可能触发反作弊检测并带来账号风险。"
                confirmLabel="开启注入"
                cancelLabel="取消"
                destructive
                testID="plugins-confirm-dialog"
                cancelTestID="plugins-confirm-cancel"
                confirmTestID="plugins-confirm-accept"
                restoreFocus={() => masterRef()?.focus()}
                onCancel={() => enableConfirm.set(false)}
                onConfirm={actions.confirmEnable}
              />
              <ConfirmDialog
                open={disableBuiltinConfirm()}
                title="停用内置游戏内代理？"
                description="停用后游戏启动时不会加载第一方代理，已拥有角色与圣遗物穿戴将暂时不可用；代理文件与设置会保留。"
                confirmLabel="停用代理"
                cancelLabel="取消"
                destructive
                testID="plugins-disable-agent-dialog"
                cancelTestID="plugins-disable-agent-cancel"
                confirmTestID="plugins-disable-agent-confirm"
                restoreFocus={() => builtinToggleRef()?.focus()}
                onCancel={() => disableBuiltinConfirm.set(false)}
                onConfirm={actions.confirmDisableBuiltin}
              />
              <ConfirmDialog
                open={deleteTarget() !== null}
                title={`删除插件「${deleteTarget()?.name ?? "该插件"}」？`}
                description={`将永久删除本机插件「${deleteTarget()?.name ?? "该插件"}」及其全部文件，已保存的参数设置会一并移除；游戏文件与其他插件不受影响。`}
                confirmLabel="删除插件"
                cancelLabel="取消"
                destructive
                testID="plugins-delete-dialog"
                cancelTestID="plugins-delete-cancel"
                confirmTestID="plugins-delete-confirm"
                restoreFocus={() => deleteRefs.get(lastDeleteDir())?.focus()}
                onCancel={actions.cancelDelete}
                onConfirm={actions.confirmDelete}
              />
              <AcquirePluginsDialog
                open={() => acquireOpen()}
                snapshot={state}
                urlDraft={() => urlDraft()}
                setUrlDraft={(value) => urlDraft.set(value)}
                localDraft={() => localDraft()}
                setLocalDraft={(value) => localDraft.set(value)}
                urlInstallControlRef={(node) => urlInstallRef.set(node)}
                actions={actions.acquire}
              />
              <ConfirmDialog
                open={urlConfirmOpen()}
                title="下载并安装外部插件？"
                description={`将从外部直链「${urlDraft().trim()}」下载并安装插件，来源未经校验，并会以管理员权限注入游戏进程。`}
                confirmLabel="下载并安装"
                cancelLabel="取消"
                destructive
                width={480}
                testID="plugins-url-confirm-dialog"
                cancelTestID="plugins-url-confirm-cancel"
                confirmTestID="plugins-url-confirm-accept"
                restoreFocus={() => urlInstallRef()?.focus()}
                onCancel={() => urlConfirmOpen.set(false)}
                onConfirm={actions.confirmUrlInstall}
              />
            </>
          );
        }}
      </If>
    </View>
  );
}
