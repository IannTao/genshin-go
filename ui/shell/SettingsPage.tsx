//! TSX System Settings page: four grouped tabs over the native settings service
//! bridge — General & Startup, Storage & Data, App Updates, About & Thanks.

import type { JSX, ViewRef } from "nsh";
import { Clipboard, Scroll, Text, View, effect, signal, windowSize } from "nsh";
import { NativeSettings, type SettingsSnapshot } from "genshin-go/native";
import {
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  Hairline,
  IconButton,
  LoadingNote,
  NoticeBanner,
  PageHeader,
  PageTabs,
  PillBadge,
  ProgressBar,
  PropertyRow,
  SegmentedControl,
  StatusChip,
  SubtleCell,
  TextInput,
  ToggleSwitch,
  type NoticeValue,
  type StatusChipStatus,
} from "../design/components";
import {
  CONTENT_MAX_WIDTH,
  LABEL_SPINE,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
  RADIUS_CONTROL,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { ICON_COPY, ICON_FOLDER, ICON_REFRESH } from "../design/icons";
import { pushNotification } from "../shell/notifications";

type TabKey = "general" | "storage" | "update" | "about";
type DialogTriggerKey =
  | "encyclopediaReset"
  | "imageClear"
  | "resetUpdate"
  | "rollback"
  | "beta";
type DataActionKind = "open-data" | "open-log" | "diagnostics";

interface SettingsActions {
  tab: () => TabKey;
  setTab: (tab: TabKey) => void;
  widthDraft: () => string;
  setWidthDraft: (value: string) => void;
  heightDraft: () => string;
  setHeightDraft: (value: string) => void;
  revertWindowSize: () => void;
  resetUpdateOpen: () => boolean;
  setResetUpdateOpen: (open: boolean) => void;
  betaOpen: () => boolean;
  setBetaOpen: (open: boolean) => void;
  rollbackOpen: () => boolean;
  setRollbackOpen: (open: boolean) => void;
  resetEncyclopediaOpen: () => boolean;
  setResetEncyclopediaOpen: (open: boolean) => void;
  clearImageOpen: () => boolean;
  setClearImageOpen: (open: boolean) => void;
  setTrigger: (name: DialogTriggerKey, node: ViewRef | null) => void;
  restoreFocus: (name: DialogTriggerKey) => void;
  setTheme: (theme: string) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  setCloseBehavior: (behavior: string) => void;
  selectWindowSizePreset: (width: number, height: number) => void;
  saveWindowSize: () => void;
  setLogLevel: (level: string) => void;
  openDataDirectory: () => void;
  openLogDirectory: () => void;
  copyDataPath: () => void;
  copyLogPath: () => void;
  exportDiagnostics: () => void;
  confirmResetUpdate: () => void;
  requestLoginRefresh: () => void;
  toggleLoginItem: () => void;
  setLaunchAsAdmin: (enabled: boolean) => void;
  retryLaunchAsAdmin: () => void;
  toggleUpdateAutoCheck: () => void;
  requestUpdateChannel: (channel: string) => void;
  confirmBetaChannel: () => void;
  toggleUpdateNotes: () => void;
  checkUpdate: () => void;
  cancelUpdate: () => void;
  skipUpdate: () => void;
  installUpdate: (immediate: boolean) => void;
  openUpdateRelease: () => void;
  confirmRollback: () => void;
  toggleEncyclopediaAutoCheck: () => void;
  refreshEncyclopedia: () => void;
  performResetEncyclopedia: () => void;
  setImageCacheLimit: (limitMb: number) => void;
  clearImageCache: () => void;
}

function receiptTone(tone: string | undefined): Tone {
  switch (tone) {
    case "accent":
    case "positive":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}

function isAlertTone(tone: string | undefined): boolean {
  return tone === "danger" || tone === "warning";
}

interface AlertEntry {
  testID: string;
  notice: NoticeValue;
}

function generalAlert(snap: SettingsSnapshot): AlertEntry | null {
  if (snap.general.notice) return null;
  const windowMessage = snap.general.windowMessage;
  if (windowMessage && isAlertTone(windowMessage.tone)) {
    return { testID: "window-size-message", notice: windowMessage };
  }
  const loginMessage = snap.general.login.message;
  if (loginMessage && isAlertTone(loginMessage.tone)) {
    return { testID: "settings-login-alert", notice: loginMessage };
  }
  return null;
}

function storageAlert(snap: SettingsSnapshot): AlertEntry | null {
  if (snap.general.notice) return null;
  const library = snap.library;
  if (library.warning) {
    return {
      testID: "encyclopedia-warning",
      notice: { tone: "warning", message: library.warning },
    };
  }
  if (library.refreshMessage && isAlertTone(library.refreshMessage.tone)) {
    return { testID: "settings-library-alert", notice: library.refreshMessage };
  }
  if (library.imageMessage && isAlertTone(library.imageMessage.tone)) {
    return { testID: "settings-image-alert", notice: library.imageMessage };
  }
  const dataMessage = snap.general.dataMessage;
  if (dataMessage && isAlertTone(dataMessage.tone)) {
    return { testID: "settings-data-message", notice: dataMessage };
  }
  return null;
}

function updateAlert(snap: SettingsSnapshot): AlertEntry | null {
  if (snap.general.notice) return null;
  const message = snap.update.message;
  if (message && isAlertTone(message.tone)) {
    return { testID: "update-message", notice: message };
  }
  const advancedMessage = snap.general.advancedMessage;
  if (advancedMessage && isAlertTone(advancedMessage.tone)) {
    return { testID: "settings-update-alert", notice: advancedMessage };
  }
  return null;
}

function aboutAlert(snap: SettingsSnapshot): AlertEntry | null {
  if (snap.general.notice) return null;
  const dataMessage = snap.general.dataMessage;
  if (dataMessage && isAlertTone(dataMessage.tone)) {
    return { testID: "settings-data-message", notice: dataMessage };
  }
  return null;
}

function dataReceiptMeta(
  kind: DataActionKind,
  message: string,
): { title: string; testID: string } {
  if (message.includes("诊断包") || message.includes("保存位置")) {
    return { title: "导出诊断包", testID: "settings-receipt-diagnostics" };
  }
  if (kind === "diagnostics") {
    return { title: "导出诊断包", testID: "settings-receipt-diagnostics" };
  }
  if (message.includes("日志")) {
    return { title: "打开日志文件夹", testID: "settings-receipt-open-log" };
  }
  return { title: "打开数据目录", testID: "settings-receipt-open-data" };
}

function isNotifiableUpdateStatus(status: string): boolean {
  return (
    status === "已是最新版本" ||
    status.startsWith("已跳过版本 ") ||
    status.startsWith("通道最新版本 ") ||
    status.startsWith("发现新版本 ") ||
    (status.startsWith("版本 ") && status.includes("已下载"))
  );
}

function windowDraftValid(value: string): boolean {
  const trimmed = value.trim();
  if (!/^\d+$/.test(trimmed)) return false;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed > 0 && parsed <= 4294967295;
}

function loginStatusTone(statusText: string): StatusChipStatus {
  if (statusText.startsWith("正在")) return "pending";
  if (statusText.startsWith("已开启")) return "done";
  if (statusText.startsWith("不可用")) return "warning";
  return "neutral";
}

function adminStatusTone(statusText: string): StatusChipStatus {
  if (statusText.startsWith("当前已以管理员")) return "done";
  if (statusText.startsWith("正在请求")) return "pending";
  if (
    statusText.startsWith("当前运行方式不支持") ||
    statusText.startsWith("开机自启时")
  ) {
    return "warning";
  }
  return "neutral";
}

function permissionSummary(statusText: string): string {
  if (statusText.startsWith("当前已以管理员")) return "管理员权限";
  if (statusText.startsWith("当前运行方式不支持")) return "不支持提权";
  if (statusText.startsWith("正在请求")) return "正在请求管理员权限";
  return "标准权限";
}

function SettingsCard(props: {
  testID?: string;
  title: string;
  children: JSX.Element;
  style?: object;
}) {
  return (
    <Card
      testID={props.testID}
      style={[
        { width: "100%", minWidth: 0, gap: SPACE_3, alignItems: "stretch" },
        props.style,
      ]}
    >
      <CardHeading>{props.title}</CardHeading>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>{props.children}</View>
    </Card>
  );
}

function SettingsRow(props: {
  testID?: string;
  label: string;
  labelTestID?: string;
  alignTop?: boolean;
  children: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: props.alignTop ? "flex-start" : "center",
        gap: SPACE_3,
      }}
    >
      <View testID={props.labelTestID} style={{ width: LABEL_SPINE, flexShrink: 0 }}>
        <Text
          style={{
            paddingTop: props.alignTop ? SPACE_1 : 0,
            fontSize: BODY,
            color: p().mutedInk,
          }}
        >
          {props.label}
        </Text>
      </View>
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: props.alignTop ? "flex-start" : "center",
          gap: SPACE_2,
        }}
      >
        {props.children}
      </View>
    </View>
  );
}

function ActionRow(props: { children: JSX.Element }) {
  return (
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
      {props.children}
    </View>
  );
}

function WindowSizeInput(props: {
  testID: string;
  label: string;
  placeholder: string;
  value: string;
  invalid: boolean;
  onChange: (value: string) => void;
}) {
  return (
    <TextInput
      testID={props.testID}
      accessibilityLabel={props.label}
      placeholder={props.placeholder}
      value={props.value}
      invalid={props.invalid}
      onChange={({ value }) => props.onChange(value)}
      style={{ width: 112 }}
    />
  );
}

function PathRow(props: {
  label: string;
  labelTestID: string;
  valueTestID: string;
  value: string;
  copyTestID: string;
  openTestID: string;
  copyLabel: string;
  openLabel: string;
  onCopy: () => void;
  onOpen: () => void;
}) {
  const available = () => props.value !== "" && props.value !== "不可用";
  return (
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
      <View testID={props.labelTestID} style={{ width: LABEL_SPINE, flexShrink: 0 }}>
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.label}</Text>
      </View>
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <View style={{ flex: 1, minWidth: 0 }}>
          <Text
            testID={props.valueTestID}
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              color: available() ? p().ink : p().mutedInk,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {props.value}
          </Text>
        </View>
        <IconButton
          testID={props.copyTestID}
          icon={ICON_COPY}
          label={props.copyLabel}
          tooltip="复制路径"
          compact
          disabled={!available()}
          onPress={props.onCopy}
        />
        <IconButton
          testID={props.openTestID}
          icon={ICON_FOLDER}
          label={props.openLabel}
          tooltip={props.openLabel}
          variant="outline"
          compact
          disabled={!available()}
          onPress={props.onOpen}
        />
      </View>
    </View>
  );
}

function ConfirmImpactList(props: {
  testID: string;
  will: readonly string[];
  keep: readonly string[];
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
        gap: SPACE_2,
      }}
    >
      <SubtleCell
        testID={`${props.testID}-will`}
        label="将执行"
        labelTestID={`${props.testID}-will-label`}
        style={{ minWidth: 0, alignItems: "stretch" }}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
          <Each of={props.will} key={(line) => line}>
            {(line) => (
              <Text style={{ fontSize: BODY, color: p().ink }}>{line()}</Text>
            )}
          </Each>
        </View>
      </SubtleCell>
      <SubtleCell
        testID={`${props.testID}-keep`}
        label="会保留"
        labelTestID={`${props.testID}-keep-label`}
        style={{ minWidth: 0, alignItems: "stretch" }}
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
          <Each of={props.keep} key={(line) => line}>
            {(line) => (
              <Text style={{ fontSize: BODY, color: p().bodyInk }}>{line()}</Text>
            )}
          </Each>
        </View>
      </SubtleCell>
    </View>
  );
}

const ABOUT_LICENSES: readonly {
  testID: string;
  badgeTestID: string;
  name: string;
  description: string;
  badge: string;
}[] = [
  {
    testID: "about-license-genshin-db",
    badgeTestID: "about-license-genshin-db-badge",
    name: "theBowja/genshin-db",
    description: "游戏资料包的简体中文资料与成就版本数据。",
    badge: "MIT License",
  },
  {
    testID: "about-license-snap-metadata",
    badgeTestID: "about-license-snap-metadata-badge",
    name: "SnapHutaoRemasteringProject/Snap.Metadata",
    description: "角色、武器与圣遗物属性数值的校对参考。",
    badge: "MIT License",
  },
  {
    testID: "about-license-genshin-optimizer",
    badgeTestID: "about-license-genshin-optimizer-badge",
    name: "frzyc/genshin-optimizer",
    description: "角色配装与属性计算规则的参考。",
    badge: "MIT License",
  },
  {
    testID: "about-license-anime-game-data",
    badgeTestID: "about-license-anime-game-data-badge",
    name: "DimbreathBot/AnimeGameData",
    description: "游戏内文本与资源整理的参考。",
    badge: "数据致谢",
  },
  {
    testID: "about-license-auto-artifactarium",
    badgeTestID: "about-license-auto-artifactarium-badge",
    name: "auto-artifactarium",
    description: "内置抓包的协议定义与登录解密支持。",
    badge: "MIT License",
  },
];

const WINDOW_PRESETS = [
  { value: "1280x720", label: "1280 × 720", width: 1280, height: 720 },
  { value: "1920x1280", label: "1920 × 1280", width: 1920, height: 1280 },
] as const;

const CACHE_LIMIT_OPTIONS = [
  { value: "128", label: "128 MB" },
  { value: "256", label: "256 MB" },
  { value: "512", label: "512 MB" },
  { value: "1024", label: "1 GB" },
] as const;

function TabBar(props: { actions: SettingsActions }) {
  return (
    <PageTabs
      label="设置页签"
      testIDPrefix="settings-tab"
      value={props.actions.tab()}
      options={[
        { value: "general", label: "通用与启动" },
        { value: "storage", label: "存储与资料" },
        { value: "update", label: "应用更新" },
        { value: "about", label: "关于与致谢" },
      ]}
      onChange={(value) => props.actions.setTab(value as TabKey)}
    />
  );
}

function SettingsColumns(props: {
  testID: string;
  single: () => boolean;
  children: JSX.Element;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: props.single()
          ? "minmax(0, 1fr)"
          : "repeat(2, minmax(0, 1fr))",
        gap: SPACE_4,
        alignItems: "start",
      }}
    >
      {props.children}
    </View>
  );
}

function GeneralTab(
  snap: () => SettingsSnapshot,
  actions: SettingsActions,
  single: () => boolean,
) {
  const general = () => snap().general;
  const widthInvalid = () => !windowDraftValid(actions.widthDraft());
  const heightInvalid = () => !windowDraftValid(actions.heightDraft());
  const dirty = () =>
    actions.widthDraft().trim() !== String(general().windowWidth) ||
    actions.heightDraft().trim() !== String(general().windowHeight);
  const valid = () => !widthInvalid() && !heightInvalid();
  const savedPreset = () => {
    const preset = WINDOW_PRESETS.find(
      (item) =>
        item.width === general().windowWidth && item.height === general().windowHeight,
    );
    return preset ? preset.value : "custom";
  };

  return (
    <View testID="settings-general" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={generalAlert(snap())}>
        {(alert) => (
          <NoticeBanner testID={alert().testID} notice={alert().notice} />
        )}
      </If>
      <SettingsColumns testID="settings-general-grid" single={single}>
        <SettingsCard testID="settings-card-appearance" title="外观与窗口">
          <SettingsRow label="界面主题">
            <SegmentedControl
              label="界面主题"
              testID="theme-option"
              value={general().theme}
              options={[
                { value: "system", label: "跟随系统" },
                { value: "light", label: "浅色" },
                { value: "dark", label: "深色" },
              ]}
              onChange={(value) => actions.setTheme(value)}
            />
          </SettingsRow>
          <Hairline />
          <SettingsRow label="左侧导航">
            <SegmentedControl
              label="左侧导航"
              testID="sidebar-option"
              value={general().sidebarCollapsed ? "collapsed" : "expanded"}
              options={[
                { value: "expanded", label: "展开" },
                { value: "collapsed", label: "仅图标" },
              ]}
              onChange={(value) => actions.setSidebarCollapsed(value === "collapsed")}
            />
          </SettingsRow>
          <Hairline />
          <SettingsRow label="关闭窗口时">
            <SegmentedControl
              label="关闭窗口时"
              testID="startup-close"
              value={general().closeBehavior}
              options={[
                { value: "quit", label: "退出应用" },
                { value: "tray", label: "最小化到托盘" },
              ]}
              onChange={(value) => actions.setCloseBehavior(value)}
            />
          </SettingsRow>
          <Hairline />
          <SettingsRow label="窗口大小" alignTop>
            <View
              testID="settings-window-size"
              style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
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
                  label="窗口大小预设"
                  testID="window-size"
                  value={savedPreset()}
                  options={[
                    ...WINDOW_PRESETS.map((preset) => ({
                      value: preset.value,
                      label: preset.label,
                    })),
                    { value: "custom", label: "自定义" },
                  ]}
                  onChange={(value) => {
                    const preset = WINDOW_PRESETS.find((item) => item.value === value);
                    if (preset) actions.selectWindowSizePreset(preset.width, preset.height);
                  }}
                />
                <Text
                  testID="window-size-note"
                  style={{
                    marginLeft: "auto",
                    fontSize: META,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                    textAlign: "right",
                  }}
                >
                  默认 1920 × 1280 · 最小 760 × 600 · 下次启动生效
                </Text>
              </View>
              <View
                testID="settings-window-custom"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "flex-start",
                  gap: SPACE_3,
                }}
              >
                <View style={{ minWidth: 0, gap: SPACE_1 }}>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>宽</Text>
                  <WindowSizeInput
                    testID="window-size-width-input"
                    label="窗口宽度（像素）"
                    placeholder="宽"
                    value={actions.widthDraft()}
                    invalid={widthInvalid()}
                    onChange={actions.setWidthDraft}
                  />
                  <If when={widthInvalid()}>
                    <Text
                      testID="window-size-width-error"
                      style={{ fontSize: META, color: p().dangerInk }}
                    >
                      窗口宽度需为正整数像素
                    </Text>
                  </If>
                </View>
                <View style={{ minWidth: 0, gap: SPACE_1 }}>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>高</Text>
                  <WindowSizeInput
                    testID="window-size-height-input"
                    label="窗口高度（像素）"
                    placeholder="高"
                    value={actions.heightDraft()}
                    invalid={heightInvalid()}
                    onChange={actions.setHeightDraft}
                  />
                  <If when={heightInvalid()}>
                    <Text
                      testID="window-size-height-error"
                      style={{ fontSize: META, color: p().dangerInk }}
                    >
                      窗口高度需为正整数像素
                    </Text>
                  </If>
                </View>
              </View>
              <If
                when={dirty()}
                else={
                  <View
                    style={{
                      width: "100%",
                      minWidth: 0,
                      flexDirection: "row",
                      justifyContent: "flex-end",
                    }}
                  >
                    <Button
                      testID="window-size-save"
                      label="保存窗口大小"
                      variant="primary"
                      disabled
                      onPress={actions.saveWindowSize}
                    />
                  </View>
                }
              >
                <View
                  testID="window-size-dirty-bar"
                  style={{
                    width: "100%",
                    minWidth: 0,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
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
                    testID="window-size-dirty-label"
                    style={{
                      fontSize: BODY,
                      fontWeight: "500",
                      color: p().warningInk,
                    }}
                  >
                    未保存更改
                  </Text>
                  <View style={{ flex: 1, minWidth: 0 }} />
                  <Button
                    testID="window-size-revert"
                    label="还原"
                    variant="secondary"
                    onPress={actions.revertWindowSize}
                  />
                  <Button
                    testID="window-size-save"
                    label="保存窗口大小"
                    variant="primary"
                    disabled={!valid()}
                    onPress={actions.saveWindowSize}
                  />
                </View>
              </If>
            </View>
          </SettingsRow>
        </SettingsCard>

        <SettingsCard testID="settings-card-startup" title="启动与权限">
          <SettingsRow label="开机自启">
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
              <StatusChip
                testID="startup-login-status"
                label={general().login.statusText}
                status={loginStatusTone(general().login.statusText)}
              />
              <ToggleSwitch
                testID="startup-launch-at-login"
                label="开机自启"
                checked={general().login.enabled}
                onChange={actions.toggleLoginItem}
                disabled={general().login.busy}
              />
              <IconButton
                testID="startup-login-refresh"
                icon={ICON_REFRESH}
                label="刷新开机自启状态"
                tooltip="刷新状态"
                variant="outline"
                size={30}
                disabled={general().login.busy}
                onPress={actions.requestLoginRefresh}
              />
            </View>
          </SettingsRow>
          <Hairline />
          <SettingsRow label="管理员启动" labelTestID="startup-admin-label">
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
              <StatusChip
                testID="startup-admin-status"
                label={general().admin.statusText}
                status={adminStatusTone(general().admin.statusText)}
              />
              <ToggleSwitch
                testID="startup-launch-as-admin"
                label="管理员启动"
                checked={general().admin.enabled}
                onChange={actions.setLaunchAsAdmin}
                disabled={general().admin.busy}
              />
            </View>
          </SettingsRow>
          <If when={general().admin.enabled && general().admin.canRestart}>
            <View
              testID="startup-admin-restart-row"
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
                <Text
                  testID="startup-admin-restart-reason"
                  style={{
                    flex: 1,
                    minWidth: 0,
                    fontSize: BODY,
                    color: p().mutedInk,
                  }}
                >
                  当前为标准权限，重启后生效。
                </Text>
                <Button
                  testID="startup-admin-restart"
                  label="以管理员身份重启"
                  variant="secondary"
                  onPress={actions.retryLaunchAsAdmin}
                />
              </View>
            </View>
          </If>
        </SettingsCard>
      </SettingsColumns>
    </View>
  );
}

function StorageTab(
  snap: () => SettingsSnapshot,
  actions: SettingsActions,
  single: () => boolean,
) {
  const library = () => snap().library;
  const general = () => snap().general;
  if (!library().available) {
    return (
      <View testID="settings-storage" style={{ width: "100%", minWidth: 0 }}>
        <Card style={{ width: "100%", minWidth: 0 }}>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>
            无法确定本机数据目录，游戏资料库不可用。
          </Text>
        </Card>
      </View>
    );
  }
  return (
    <View testID="settings-storage" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={storageAlert(snap())}>
        {(alert) => (
          <NoticeBanner testID={alert().testID} notice={alert().notice} />
        )}
      </If>
      <SettingsColumns testID="settings-storage-grid" single={single}>
        <SettingsCard testID="settings-card-encyclopedia" title="游戏资料包">
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <PropertyRow
              label="当前资料版本"
              valueTestID="encyclopedia-version"
              value={library().version}
            />
            <PropertyRow
              label="当前来源"
              valueTestID="encyclopedia-source"
              value={library().source}
            />
            <PropertyRow
              label="上次检查"
              valueTestID="encyclopedia-checked-at"
              value={library().checkedAt}
            />
          </View>
          <Hairline />
          <SettingsRow testID="settings-encyclopedia-preferences" label="资料包自动检查">
            <ToggleSwitch
              testID="encyclopedia-auto-check"
              label="资料包自动检查"
              checked={library().autoCheck}
              onChange={actions.toggleEncyclopediaAutoCheck}
            />
          </SettingsRow>
          <Hairline />
          <ActionRow>
            <Button
              testID="encyclopedia-refresh"
              label={library().refreshing ? "正在检查更新…" : "检查更新"}
              variant="primary"
              disabled={library().refreshing}
              onPress={actions.refreshEncyclopedia}
            />
            <Button
              testID="encyclopedia-reset"
              label="重置资料包缓存"
              variant="secondary"
              disabled={!library().resetEnabled}
              controlRef={(node) => actions.setTrigger("encyclopediaReset", node)}
              onPress={() => actions.setResetEncyclopediaOpen(true)}
            />
          </ActionRow>
          <ConfirmDialog
            testID="encyclopedia-reset-dialog"
            cancelTestID="encyclopedia-reset-cancel"
            confirmTestID="encyclopedia-reset-confirm"
            open={actions.resetEncyclopediaOpen()}
            title="确认重置资料包缓存？"
            confirmLabel="重置资料包缓存"
            destructive
            width={520}
            restoreFocus={() => actions.restoreFocus("encyclopediaReset")}
            onCancel={() => actions.setResetEncyclopediaOpen(false)}
            onConfirm={() => {
              actions.setResetEncyclopediaOpen(false);
              actions.performResetEncyclopedia();
            }}
          >
            <ConfirmImpactList
              testID="encyclopedia-reset-impact"
              will={["删除已下载的资料包缓存", "回退到内置资料包"]}
              keep={["游戏记录与成就", "图片缓存", "本机设置与日志"]}
            />
          </ConfirmDialog>
        </SettingsCard>

        <SettingsCard testID="settings-card-image-cache" title="图片缓存">
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <Text
              testID="image-cache-used"
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {library().imageUsedText}
            </Text>
            <View
              testID="image-cache-progress"
              style={{ width: "100%", minWidth: 0 }}
            >
              <ProgressBar
                testID="image-cache-progress-bar"
                label="图片缓存占用"
                value={Math.min(1, Math.max(0, library().imageProgress / 100))}
              />
            </View>
          </View>
          <Hairline />
          <SettingsRow label="缓存空间上限">
            <SegmentedControl
              label="缓存空间上限"
              testID="image-cache-limit"
              value={String(library().imageLimitMb)}
              options={CACHE_LIMIT_OPTIONS.map((option) => ({
                value: option.value,
                label: option.label,
              }))}
              onChange={(value) => actions.setImageCacheLimit(Number(value))}
            />
          </SettingsRow>
          <Hairline />
          <ActionRow>
            <Button
              testID="image-cache-clear"
              label="清理图片缓存"
              variant="secondary"
              disabled={!library().imageClearEnabled}
              controlRef={(node) => actions.setTrigger("imageClear", node)}
              onPress={() => actions.setClearImageOpen(true)}
            />
          </ActionRow>
          <ConfirmDialog
            testID="image-cache-clear-dialog"
            cancelTestID="image-cache-clear-cancel"
            confirmTestID="image-cache-clear-confirm"
            open={actions.clearImageOpen()}
            title="确认清理图片缓存？"
            confirmLabel="清理图片缓存"
            destructive
            width={520}
            restoreFocus={() => actions.restoreFocus("imageClear")}
            onCancel={() => actions.setClearImageOpen(false)}
            onConfirm={() => {
              actions.setClearImageOpen(false);
              actions.clearImageCache();
            }}
          >
            <ConfirmImpactList
              testID="image-cache-clear-impact"
              will={["删除本机已缓存的全部图片"]}
              keep={["游戏记录与成就", "资料包缓存", "本机设置与日志"]}
            />
          </ConfirmDialog>
        </SettingsCard>

        <SettingsCard testID="settings-card-storage-locations" title="存储位置">
          <PropertyRow
            label="本地数据大小"
            labelTestID="settings-database-label"
            valueTestID="settings-database-size"
            value={general().databaseSize}
          />
          <Hairline />
          <PathRow
            label="数据目录"
            labelTestID="settings-data-directory-label"
            valueTestID="settings-data-directory"
            value={general().dataDir}
            copyTestID="settings-copy-data-directory"
            openTestID="settings-open-data-directory"
            copyLabel="复制数据目录路径"
            openLabel="打开数据目录"
            onCopy={actions.copyDataPath}
            onOpen={actions.openDataDirectory}
          />
          <Hairline />
          <PathRow
            label="日志目录"
            labelTestID="settings-log-directory-label"
            valueTestID="settings-log-directory"
            value={general().logsDir}
            copyTestID="settings-copy-log-directory"
            openTestID="settings-open-log-directory"
            copyLabel="复制日志目录路径"
            openLabel="打开日志文件夹"
            onCopy={actions.copyLogPath}
            onOpen={actions.openLogDirectory}
          />
        </SettingsCard>

        <SettingsCard testID="settings-card-local-diagnostics" title="本地诊断">
          <SettingsRow label="日志级别">
            <SegmentedControl
              label="日志级别"
              testID="log-level"
              value={general().logLevel}
              options={[
                { value: "error", label: "错误" },
                { value: "warn", label: "警告" },
                { value: "info", label: "信息" },
                { value: "debug", label: "调试" },
              ]}
              onChange={actions.setLogLevel}
            />
          </SettingsRow>
          <Hairline />
          <ActionRow>
            <Button
              testID="settings-export-diagnostics"
              label="导出诊断包"
              variant="secondary"
              disabled={general().exportBusy}
              onPress={actions.exportDiagnostics}
            />
          </ActionRow>
        </SettingsCard>
      </SettingsColumns>
    </View>
  );
}

function UpdateTab(
  snap: () => SettingsSnapshot,
  actions: SettingsActions,
  single: () => boolean,
) {
  const update = () => snap().update;
  const latest = () => update().status === "已是最新版本";
  const primaryState = () => update().phase === "ready";
  const releaseState = () =>
    update().phase === "failed" && update().failureRequiresRelease;

  return (
    <View testID="settings-updates" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={updateAlert(snap())}>
        {(alert) => (
          <NoticeBanner testID={alert().testID} notice={alert().notice} />
        )}
      </If>
      <If
        when={update().available}
        else={
          <SettingsCard testID="settings-card-update" title="应用更新">
            <View testID="update-version">
              <Text
                style={{
                  fontSize: BODY,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`当前版本 ${snap().appVersion}`}
              </Text>
            </View>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              当前环境无法读取应用更新状态。
            </Text>
          </SettingsCard>
        }
      >
        <SettingsColumns testID="settings-updates-grid" single={single}>
          <SettingsCard testID="settings-card-update" title="应用更新">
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
                testID="update-version"
                style={{
                  fontSize: BODY,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {`当前版本 ${snap().appVersion}`}
              </Text>
              <If
                when={latest()}
                else={
                  <Text
                    testID="update-status"
                    style={{
                      fontSize: BODY,
                      fontWeight: "500",
                      color: p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {update().status}
                  </Text>
                }
              >
                <StatusChip
                  testID="update-status"
                  textTestID="update-status-text"
                  label={update().status}
                  status="done"
                />
              </If>
            </View>
            <If when={update().phase === "downloading"}>
              <View
                testID="update-progress"
                style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
              >
                <Text
                  style={{
                    fontSize: BODY,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {`已下载 ${formatMegabytes(update().downloadedBytes)} / ${formatMegabytes(update().totalBytes)}`}
                </Text>
                <ProgressBar
                  testID="update-progress-bar"
                  label="更新下载进度"
                  value={
                    update().totalBytes > 0
                      ? Math.min(1, update().downloadedBytes / update().totalBytes)
                      : 0
                  }
                />
              </View>
            </If>
            <Hairline />
            <ActionRow>
              <If when={update().phase === "downloading"}>
                <Button
                  testID="update-cancel"
                  label="取消下载"
                  variant="secondary"
                  onPress={actions.cancelUpdate}
                />
              </If>
              <If when={primaryState()}>
                <Button
                  testID="update-install"
                  label="立即重启并更新"
                  variant="primary"
                  onPress={() => actions.installUpdate(true)}
                />
              </If>
              <If when={primaryState()}>
                <Button
                  testID="update-install-on-quit"
                  label="退出后安装"
                  variant="secondary"
                  onPress={() => actions.installUpdate(false)}
                />
              </If>
              <If when={Boolean(update().skipVersion)}>
                <Button
                  testID="update-skip"
                  label="忽略此版本"
                  variant="secondary"
                  onPress={actions.skipUpdate}
                />
              </If>
              <If when={releaseState()}>
                <Button
                  testID="update-open-release"
                  label="打开发布页"
                  variant="primary"
                  onPress={actions.openUpdateRelease}
                />
              </If>
              <Button
                testID="update-check"
                label="检查更新"
                variant={
                  primaryState() || releaseState() ? "secondary" : "primary"
                }
                disabled={!update().checkEnabled}
                onPress={actions.checkUpdate}
              />
              <If when={Boolean(update().notesPreview)}>
                <Button
                  testID="update-notes-toggle"
                  label={update().notesExpanded ? "收起更新说明" : "展开更新说明"}
                  variant="secondary"
                  onPress={actions.toggleUpdateNotes}
                />
              </If>
            </ActionRow>
            <If when={Boolean(update().notesPreview) && update().notesExpanded}>
              <View
                testID="update-notes"
                style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
              >
                <Text
                  style={{
                    fontSize: BODY,
                    color: p().mutedInk,
                    fontVariant: ["tabular-nums"],
                  }}
                >
                  {update().notesPreview}
                </Text>
              </View>
            </If>
          </SettingsCard>

          <SettingsCard testID="settings-card-update-maintenance" title="通道策略与维护">
            <SettingsRow label="更新通道">
              <SegmentedControl
                label="更新通道"
                testID="update-channel"
                value={update().channel}
                options={[
                  { value: "stable", label: "稳定版" },
                  { value: "beta", label: "体验版" },
                ]}
                optionRef={(value, node) => {
                  if (value === "beta") actions.setTrigger("beta", node);
                }}
                allOptionsFocusable
                onChange={(value) => {
                  if (value === "beta") {
                    if (update().channel !== "beta") actions.setBetaOpen(true);
                  } else {
                    actions.requestUpdateChannel("stable");
                  }
                }}
              />
            </SettingsRow>
            <Hairline />
            <SettingsRow label="应用自动检查">
              <ToggleSwitch
                testID="update-auto-check"
                label="应用自动检查"
                checked={update().autoCheck}
                onChange={actions.toggleUpdateAutoCheck}
              />
            </SettingsRow>
            <If when={Boolean(update().rollbackVersion)}>
              <Hairline />
              <SettingsRow label="版本回滚">
                <Button
                  testID="update-rollback"
                  label={`回滚到 ${update().rollbackVersion ?? ""}`}
                  variant="secondary"
                  controlRef={(node) => actions.setTrigger("rollback", node)}
                  onPress={() => actions.setRollbackOpen(true)}
                />
              </SettingsRow>
            </If>
            <Hairline />
            <SettingsRow label="更新状态">
              <Button
                testID="settings-reset-update-state"
                label="重置更新状态"
                variant="secondary"
                controlRef={(node) => actions.setTrigger("resetUpdate", node)}
                onPress={() => actions.setResetUpdateOpen(true)}
              />
            </SettingsRow>
          </SettingsCard>
        </SettingsColumns>
      </If>

      <ConfirmDialog
        testID="update-beta-dialog"
        cancelTestID="update-beta-cancel"
        confirmTestID="update-beta-accept"
        open={actions.betaOpen()}
        title="切换到体验版通道？"
        confirmLabel="切换到体验版"
        destructive={false}
        width={520}
        restoreFocus={() => actions.restoreFocus("beta")}
        onCancel={() => actions.setBetaOpen(false)}
        onConfirm={() => {
          actions.setBetaOpen(false);
          actions.confirmBetaChannel();
        }}
      >
        <ConfirmImpactList
          testID="update-beta-impact"
          will={["切换到体验版通道并重新检查更新", "体验版可能不稳定"]}
          keep={[
            "游戏记录、设置与数据库",
            "可随时回滚或切回稳定版",
            "切回稳定版需等稳定版版本追上体验版",
          ]}
        />
      </ConfirmDialog>
      <ConfirmDialog
        testID="update-rollback-dialog"
        cancelTestID="update-rollback-cancel"
        confirmTestID="update-rollback-accept"
        open={actions.rollbackOpen()}
        title={`回滚到 ${update().rollbackVersion ?? ""}？`}
        confirmLabel="回滚"
        destructive
        width={520}
        restoreFocus={() => actions.restoreFocus("rollback")}
        onCancel={() => actions.setRollbackOpen(false)}
        onConfirm={() => {
          actions.setRollbackOpen(false);
          actions.confirmRollback();
        }}
      >
        <ConfirmImpactList
          testID="update-rollback-impact"
          will={[`用 ${update().rollbackVersion ?? ""} 替换当前程序并重启`]}
          keep={["游戏记录、设置与数据库"]}
        />
      </ConfirmDialog>
      <ConfirmDialog
        testID="update-state-reset-dialog"
        cancelTestID="update-state-reset-cancel"
        confirmTestID="update-state-reset-confirm"
        open={actions.resetUpdateOpen()}
        title="确认重置更新状态？"
        confirmLabel="重置更新状态"
        destructive={false}
        width={520}
        restoreFocus={() => actions.restoreFocus("resetUpdate")}
        onCancel={() => actions.setResetUpdateOpen(false)}
        onConfirm={() => {
          actions.setResetUpdateOpen(false);
          actions.confirmResetUpdate();
        }}
      >
        <ConfirmImpactList
          testID="update-state-reset-impact"
          will={["删除更新状态文件，下次启动重新检查更新"]}
          keep={["已下载的安装包", "数据库、日志与游戏文件"]}
        />
      </ConfirmDialog>
    </View>
  );
}

function formatMegabytes(bytes: number): string {
  const megabytes = bytes / (1024 * 1024);
  if (megabytes < 10) return `${megabytes.toFixed(1)} MB`;
  return `${Math.round(megabytes)} MB`;
}

function AboutTab(
  snap: () => SettingsSnapshot,
  actions: SettingsActions,
  single: () => boolean,
) {
  const library = () => snap().library;
  const librarySummary = () => {
    if (library().version === "不可用" && library().source === "不可用") {
      return "不可用";
    }
    return `${library().version} · ${library().source}`;
  };
  return (
    <View testID="settings-about" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <If when={aboutAlert(snap())}>
        {(alert) => (
          <NoticeBanner testID={alert().testID} notice={alert().notice} />
        )}
      </If>
      <View
        testID="settings-about-grid"
        style={{
          width: "100%",
          minWidth: 0,
          display: "grid",
          gridTemplateColumns: single()
            ? "minmax(0, 1fr)"
            : "repeat(2, minmax(0, 1fr))",
          gap: SPACE_4,
          alignItems: "start",
        }}
      >
        <View style={{ gridColumn: single() ? "auto" : "1 / -1", minWidth: 0 }}>
          <SettingsCard testID="settings-card-environment" title="本机环境">
            <View
              testID="about-environment-grid"
              style={{
                width: "100%",
                minWidth: 0,
                display: "grid",
                gridTemplateColumns: single()
                  ? "repeat(2, minmax(0, 1fr))"
                  : "repeat(4, minmax(0, 1fr))",
                gap: SPACE_3,
              }}
            >
              <SubtleCell
                testID="about-env-language"
                label="语言"
                labelTestID="about-env-language-label"
                value="简体中文"
                valueTestID="about-env-language-value"
              />
              <SubtleCell
                testID="about-env-startup"
                label="默认启动页"
                labelTestID="about-env-startup-label"
                value="显示首页"
                valueTestID="about-env-startup-value"
              />
              <SubtleCell
                testID="about-env-library"
                label="资料包版本与来源"
                labelTestID="about-env-library-label"
                value={librarySummary()}
                valueTestID="about-env-library-value"
              />
              <SubtleCell
                testID="about-env-permission"
                label="当前运行权限"
                labelTestID="about-env-permission-label"
                value={permissionSummary(snap().general.admin.statusText)}
                valueTestID="about-env-permission-value"
              />
            </View>
          </SettingsCard>
        </View>

        <SettingsCard testID="settings-card-about-app" title="Genshin-Go">
          <Text
            testID="about-version"
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {`版本 ${snap().appVersion}`}
          </Text>
          <ActionRow>
            <Button
              testID="about-export-diagnostics"
              label="导出诊断包"
              variant="secondary"
              disabled={snap().general.exportBusy}
              onPress={actions.exportDiagnostics}
            />
            <Button
              testID="about-open-release"
              label="打开发布页"
              variant="secondary"
              onPress={actions.openUpdateRelease}
            />
          </ActionRow>
        </SettingsCard>

        <SettingsCard testID="settings-card-licenses" title="开源许可与数据致谢">
          <View
            testID="about-licenses-grid"
            style={{
              width: "100%",
              minWidth: 0,
              display: "grid",
              gridTemplateColumns: single()
                ? "minmax(0, 1fr)"
                : "repeat(2, minmax(0, 1fr))",
              gap: SPACE_3,
            }}
          >
            <Each of={ABOUT_LICENSES} key={(entry) => entry.testID}>
              {(entry) => (
                <SubtleCell
                  testID={entry().testID}
                  style={{ minWidth: 0, gap: SPACE_2, alignItems: "stretch" }}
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
                    <View style={{ flex: 1, minWidth: 0 }}>
                      <Text
                        style={{
                          fontSize: CONTROL,
                          fontWeight: "600",
                          color: p().ink,
                        }}
                      >
                        {entry().name}
                      </Text>
                    </View>
                    <PillBadge
                      testID={entry().badgeTestID}
                      label={entry().badge}
                      tone="positive"
                    />
                  </View>
                  <Text style={{ fontSize: META, color: p().mutedInk }}>
                    {entry().description}
                  </Text>
                </SubtleCell>
              )}
            </Each>
          </View>
        </SettingsCard>
      </View>
    </View>
  );
}

export function SettingsPage(props: { collapsed: boolean }) {
  const tab = signal<TabKey>("general");
  const snapshot = signal<SettingsSnapshot | null>(null);
  const draftsReady = signal(false);
  const widthDraft = signal("1920");
  const heightDraft = signal("1280");
  const resetUpdateOpen = signal(false);
  const betaOpen = signal(false);
  const rollbackOpen = signal(false);
  const resetEncyclopediaOpen = signal(false);
  const clearImageOpen = signal(false);
  const triggers = {
    encyclopediaReset: signal<ViewRef | null>(null),
    imageClear: signal<ViewRef | null>(null),
    resetUpdate: signal<ViewRef | null>(null),
    rollback: signal<ViewRef | null>(null),
    beta: signal<ViewRef | null>(null),
  };

  let dataActionKind: DataActionKind = "open-data";
  let handledDataRevision: number | null = null;
  let previousSnapshot: SettingsSnapshot | null = null;

  const setTrigger = (name: DialogTriggerKey, node: ViewRef | null) => {
    triggers[name].set(node);
  };

  const restoreFocus = (name: DialogTriggerKey) => {
    triggers[name]()?.focus();
  };

  const pushDataReceipt = (
    message: string,
    tone: string,
    kind: DataActionKind = dataActionKind,
  ) => {
    const meta = dataReceiptMeta(kind, message);
    pushNotification({
      tone: receiptTone(tone),
      title: meta.title,
      message,
      source: "settings",
      testID: meta.testID,
    });
  };

  const reportChanges = (previous: SettingsSnapshot, next: SettingsSnapshot) => {
    const beforeData = previous.general.dataMessage?.message ?? null;
    const nextData = next.general.dataMessage;
    if (
      nextData &&
      nextData.message !== beforeData &&
      handledDataRevision !== next.revision
    ) {
      pushDataReceipt(nextData.message, nextData.tone);
    }
    handledDataRevision = next.revision;

    const beforeLogin = previous.general.login.message?.message ?? null;
    const nextLogin = next.general.login.message;
    if (nextLogin && nextLogin.message !== beforeLogin) {
      pushNotification({
        tone: receiptTone(nextLogin.tone),
        title: "开机自启",
        message: nextLogin.message,
        source: "settings",
        testID: "settings-receipt-login",
      });
    }

    const beforeAdmin = previous.general.admin.notice?.message ?? null;
    const nextAdmin = next.general.admin.notice;
    if (nextAdmin && nextAdmin.message !== beforeAdmin) {
      pushNotification({
        tone: receiptTone(nextAdmin.tone),
        title: "管理员启动",
        message: nextAdmin.message,
        source: "settings",
        testID: "settings-receipt-admin",
      });
    }

    const beforeUpdateMessage = previous.update.message?.message ?? null;
    const nextUpdateMessage = next.update.message;
    if (nextUpdateMessage && nextUpdateMessage.message !== beforeUpdateMessage) {
      pushNotification({
        tone: receiptTone(nextUpdateMessage.tone),
        title: "应用更新",
        message: nextUpdateMessage.message,
        source: "settings",
        testID: "settings-receipt-update-message",
      });
    }
    if (
      next.update.available &&
      next.update.status !== previous.update.status &&
      isNotifiableUpdateStatus(next.update.status)
    ) {
      pushNotification({
        tone: next.update.status === "已是最新版本" ? "accent" : "neutral",
        title: "应用更新",
        message: next.update.status,
        source: "settings",
        testID: "settings-receipt-update-status",
      });
    }

    const beforeRefresh = previous.library.refreshMessage?.message ?? null;
    const nextRefresh = next.library.refreshMessage;
    const refreshFinished =
      previous.library.refreshing && !next.library.refreshing;
    if (
      nextRefresh &&
      (nextRefresh.message !== beforeRefresh || refreshFinished)
    ) {
      pushNotification({
        tone: receiptTone(nextRefresh.tone),
        title: "游戏资料包",
        message: nextRefresh.message,
        source: "settings",
        testID: "settings-receipt-encyclopedia",
      });
    }

    const beforeImage = previous.library.imageMessage?.message ?? null;
    const nextImage = next.library.imageMessage;
    if (nextImage && nextImage.message !== beforeImage) {
      pushNotification({
        tone: receiptTone(nextImage.tone),
        title: "图片缓存",
        message: nextImage.message,
        source: "settings",
        testID: "settings-receipt-image-cache",
      });
    }
  };

  const apply = (next: SettingsSnapshot) => {
    const current = snapshot();
    if (current && next.revision < current.revision) return;
    const previous = previousSnapshot;
    snapshot.set(next);
    if (!draftsReady()) {
      draftsReady.set(true);
      widthDraft.set(String(next.general.windowWidth));
      heightDraft.set(String(next.general.windowHeight));
      handledDataRevision = next.revision;
    }
    if (previous) reportChanges(previous, next);
    previousSnapshot = next;
  };

  const run = (action: Promise<SettingsSnapshot>) => {
    action.then((next) => apply(next)).catch(() => {});
  };

  const runWindowAction = (
    action: Promise<SettingsSnapshot>,
    syncDraft: boolean,
  ) => {
    action
      .then((next) => {
        const notice = next.general.windowMessage;
        if (notice) {
          pushNotification({
            tone: receiptTone(notice.tone),
            title: "窗口大小",
            message: notice.message,
            source: "settings",
            testID: "settings-receipt-window-size",
          });
        }
        apply(next);
        if (syncDraft || next.general.windowMessage?.tone !== "danger") {
          widthDraft.set(String(next.general.windowWidth));
          heightDraft.set(String(next.general.windowHeight));
        }
      })
      .catch(() => {});
  };

  const runDataAction = (
    action: Promise<SettingsSnapshot>,
    kind: DataActionKind,
  ) => {
    dataActionKind = kind;
    action
      .then((next) => {
        const notice = next.general.dataMessage;
        if (notice && handledDataRevision !== next.revision) {
          pushDataReceipt(notice.message, notice.tone, kind);
          handledDataRevision = next.revision;
        }
        apply(next);
      })
      .catch(() => {});
  };

  const copyPath = (kind: "data" | "log") => {
    const value =
      kind === "data" ? snapshot()?.general.dataDir : snapshot()?.general.logsDir;
    if (!value || value === "不可用") return;
    const report = (failed: boolean) => {
      pushNotification({
        tone: failed ? "danger" : "accent",
        title: "复制路径",
        message: failed
          ? "复制失败，请手动选择路径。"
          : kind === "data"
            ? "已复制数据目录路径。"
            : "已复制日志目录路径。",
        source: "settings",
        testID: "settings-receipt-copy",
      });
    };
    Clipboard.writeText(value)
      .then((result) => report(result === "failed"))
      .catch(() => report(true));
  };

  const actions: SettingsActions = {
    tab: () => tab(),
    setTab: (next) => tab.set(next),
    widthDraft: () => widthDraft(),
    setWidthDraft: (value) => widthDraft.set(value),
    heightDraft: () => heightDraft(),
    setHeightDraft: (value) => heightDraft.set(value),
    revertWindowSize: () => {
      const current = snapshot();
      if (!current) return;
      widthDraft.set(String(current.general.windowWidth));
      heightDraft.set(String(current.general.windowHeight));
    },
    resetUpdateOpen: () => resetUpdateOpen(),
    setResetUpdateOpen: (open) => resetUpdateOpen.set(open),
    betaOpen: () => betaOpen(),
    setBetaOpen: (open) => betaOpen.set(open),
    rollbackOpen: () => rollbackOpen(),
    setRollbackOpen: (open) => rollbackOpen.set(open),
    resetEncyclopediaOpen: () => resetEncyclopediaOpen(),
    setResetEncyclopediaOpen: (open) => resetEncyclopediaOpen.set(open),
    clearImageOpen: () => clearImageOpen(),
    setClearImageOpen: (open) => clearImageOpen.set(open),
    setTrigger,
    restoreFocus,
    setTheme: (theme) => run(NativeSettings.setTheme(theme)),
    setSidebarCollapsed: (collapsed) => run(NativeSettings.setSidebarCollapsed(collapsed)),
    setCloseBehavior: (behavior) => run(NativeSettings.setCloseBehavior(behavior)),
    selectWindowSizePreset: (width, height) =>
      runWindowAction(NativeSettings.selectWindowSizePreset(width, height), true),
    saveWindowSize: () =>
      runWindowAction(
        NativeSettings.saveWindowSize(widthDraft(), heightDraft()),
        false,
      ),
    setLogLevel: (level) => run(NativeSettings.setLogLevel(level)),
    openDataDirectory: () =>
      runDataAction(NativeSettings.openDataDirectory(), "open-data"),
    openLogDirectory: () =>
      runDataAction(NativeSettings.openLogDirectoryInData(), "open-log"),
    copyDataPath: () => copyPath("data"),
    copyLogPath: () => copyPath("log"),
    exportDiagnostics: () =>
      runDataAction(NativeSettings.exportDiagnostics(), "diagnostics"),
    confirmResetUpdate: () => {
      NativeSettings.confirmResetUpdate()
        .then((next) => {
          const notice = next.general.advancedMessage;
          if (notice) {
            pushNotification({
              tone: receiptTone(notice.tone),
              title: "更新状态",
              message: notice.message,
              source: "settings",
              testID: "settings-receipt-reset-update",
            });
          }
          apply(next);
        })
        .catch(() => {});
    },
    requestLoginRefresh: () => run(NativeSettings.requestLoginRefresh()),
    toggleLoginItem: () => run(NativeSettings.toggleLoginItem()),
    setLaunchAsAdmin: (enabled) => run(NativeSettings.setLaunchAsAdmin(enabled)),
    retryLaunchAsAdmin: () => run(NativeSettings.retryLaunchAsAdmin()),
    toggleUpdateAutoCheck: () => run(NativeSettings.toggleUpdateAutoCheck()),
    requestUpdateChannel: (channel) => run(NativeSettings.requestUpdateChannel(channel)),
    confirmBetaChannel: () => run(NativeSettings.confirmBetaChannel()),
    toggleUpdateNotes: () => run(NativeSettings.toggleUpdateNotes()),
    checkUpdate: () => run(NativeSettings.checkUpdate()),
    cancelUpdate: () => run(NativeSettings.cancelUpdate()),
    skipUpdate: () => run(NativeSettings.skipUpdate()),
    installUpdate: (immediate) => run(NativeSettings.installUpdate(immediate)),
    openUpdateRelease: () => run(NativeSettings.openUpdateRelease()),
    confirmRollback: () => run(NativeSettings.confirmRollback()),
    toggleEncyclopediaAutoCheck: () => run(NativeSettings.toggleEncyclopediaAutoCheck()),
    refreshEncyclopedia: () => run(NativeSettings.refreshEncyclopedia()),
    performResetEncyclopedia: () => run(NativeSettings.performResetEncyclopedia()),
    setImageCacheLimit: (limitMb) => run(NativeSettings.setImageCacheLimit(limitMb)),
    clearImageCache: () => run(NativeSettings.clearImageCache()),
  };

  effect(() => {
    let active = true;
    let token: number | null = null;
    let delivered = false;
    NativeSettings.subscribe((next) => {
      delivered = true;
      if (active) apply(next);
    })
      .then((subscription) => {
        if (!active) {
          NativeSettings.unsubscribe(subscription.token);
          return;
        }
        token = subscription.token;
        if (!delivered) apply(subscription.snapshot);
      })
      .catch(() => {});
    return () => {
      active = false;
      if (token !== null) {
        const current = token;
        token = null;
        NativeSettings.unsubscribe(current);
      }
    };
  });

  return (
    <View style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}>
      <If
        when={snapshot()}
        else={
          <Scroll
            testID="settings-loading-scroll"
            style={{ flex: 1, minHeight: 0, minWidth: 0 }}
            contentStyle={{ alignItems: "center" }}
          >
            <View
              testID="settings-loading"
              style={{
                width: "100%",
                maxWidth: CONTENT_MAX_WIDTH,
                minWidth: 0,
                padding:
                  windowSize().width -
                    (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
                    1 <
                  NARROW_CONTENT_WIDTH
                    ? SPACE_3
                    : SPACE_7,
                gap: SPACE_3,
              }}
            >
              <PageHeader title="系统设置" />
              <LoadingNote testID="settings-loading-note" label="正在读取设置…" />
            </View>
          </Scroll>
        }
      >
        {(snap) => {
          const narrow = () =>
            windowSize().width -
              (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
              1 <
            NARROW_CONTENT_WIDTH;
          const contentWidth = () =>
            Math.min(
              windowSize().width -
                (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
                1,
              CONTENT_MAX_WIDTH,
            );
          const single = () => contentWidth() < OVERVIEW_TWO_COLUMN_WIDTH;
          return (
            <Scroll
              testID="launcher-settings-scroll"
              style={{ flex: 1, minHeight: 0, minWidth: 0 }}
              contentStyle={{ alignItems: "center" }}
            >
              <View
                testID="launcher-page-shell"
                style={{
                  width: "100%",
                  maxWidth: CONTENT_MAX_WIDTH,
                  minWidth: 0,
                  padding: narrow() ? SPACE_3 : SPACE_7,
                  gap: SPACE_3,
                }}
              >
                <PageHeader title="系统设置" />
                <TabBar actions={actions} />
                <If when={snap().general.notice}>
                  {(notice) => (
                    <NoticeBanner testID="settings-notice" notice={notice()} />
                  )}
                </If>
                <If when={actions.tab() === "general"}>
                  {GeneralTab(snap, actions, single)}
                </If>
                <If when={actions.tab() === "storage"}>
                  {StorageTab(snap, actions, single)}
                </If>
                <If when={actions.tab() === "update"}>
                  {UpdateTab(snap, actions, single)}
                </If>
                <If when={actions.tab() === "about"}>
                  {AboutTab(snap, actions, single)}
                </If>
              </View>
            </Scroll>
          );
        }}
      </If>
    </View>
  );
}
