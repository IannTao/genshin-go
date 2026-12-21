//! TSX System Settings page: General, Updates, Library and About tabs over
//! the native settings service bridge.

import type { JSX } from "nsh";
import { Scroll, Text, View, effect, signal, windowSize } from "nsh";
import { Input, Progress, Tab, Tabs } from "nsh/base";
import { NativeSettings, type SettingsSnapshot } from "genshin-go/native";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  PillBadge,
  SegmentedControl,
  ToggleSwitch,
} from "../design/components";
import {
  CONTENT_NARROW_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
  RADIUS_INDICATOR,
  SIDEBAR_COLLAPSED_WIDTH,
  SIDEBAR_EXPANDED_WIDTH,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
  SPACE_6,
  SPACE_7,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META, PAGE_TITLE } from "../design/typography";

type TabKey = "general" | "update" | "library" | "about";
type NoticeValue = { tone: string; message: string } | null | undefined;

interface SettingsActions {
  tab: () => TabKey;
  setTab: (tab: TabKey) => void;
  widthDraft: () => string;
  setWidthDraft: (value: string) => void;
  heightDraft: () => string;
  setHeightDraft: (value: string) => void;
  learnMoreOpen: () => boolean;
  setLearnMoreOpen: (open: boolean) => void;
  resetUpdateOpen: () => boolean;
  setResetUpdateOpen: (open: boolean) => void;
  betaOpen: () => boolean;
  setBetaOpen: (open: boolean) => void;
  rollbackOpen: () => boolean;
  setRollbackOpen: (open: boolean) => void;
  resetEncyclopediaOpen: () => boolean;
  setResetEncyclopediaOpen: (open: boolean) => void;
  setTheme: (theme: string) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  setCloseBehavior: (behavior: string) => void;
  selectWindowSizePreset: (width: number, height: number) => void;
  saveWindowSize: () => void;
  setLogLevel: (level: string) => void;
  toggleAdvanced: () => void;
  openDataDirectory: () => void;
  openLogDirectoryInData: () => void;
  openLogDirectoryInAdvanced: () => void;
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

function noticeTone(tone: string): Tone {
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

function NoticeBanner(props: { testID?: string; notice: NoticeValue }) {
  return (
    <If when={props.notice}>
      {(notice) => (
        <AlertBanner
          testID={props.testID}
          tone={noticeTone(notice().tone)}
          message={notice().message}
        />
      )}
    </If>
  );
}

function Hairline() {
  return <View style={{ width: "100%", height: 1, backgroundColor: p().border }} />;
}

function SettingsCard(props: {
  testID?: string;
  title: string;
  description?: string;
  children: JSX.Element;
}) {
  return (
    <Card testID={props.testID} style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <CardHeading>{props.title}</CardHeading>
      {props.description ? (
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>{props.description}</Text>
      ) : null}
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>{props.children}</View>
    </Card>
  );
}

function SettingsRow(props: { label: string; children: JSX.Element }) {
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
      <Text style={{ width: 120, flexShrink: 0, fontSize: BODY, color: p().mutedInk }}>
        {props.label}
      </Text>
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
        }}
      >
        {props.children}
      </View>
    </View>
  );
}

function DetailRow(props: { label: string; testID: string; value: string; tabular?: boolean }) {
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
      <Text style={{ width: 96, flexShrink: 0, fontSize: BODY, color: p().mutedInk }}>
        {props.label}
      </Text>
      <View testID={props.testID} style={{ flex: 1, minWidth: 0 }}>
        <Text
          style={{
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: props.tabular === false ? undefined : ["tabular-nums"],
          }}
        >
          {props.value}
        </Text>
      </View>
    </View>
  );
}

function PathRow(props: { label: string; testID: string; value: string }) {
  return (
    <View
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "flex-start",
        gap: SPACE_3,
      }}
    >
      <Text style={{ width: 96, flexShrink: 0, fontSize: BODY, color: p().mutedInk }}>
        {props.label}
      </Text>
      <View testID={props.testID} style={{ flex: 1, minWidth: 0 }}>
        <Text style={{ fontSize: BODY, color: p().ink }}>{props.value}</Text>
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

function SettingsInput(props: {
  testID: string;
  label: string;
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <Input
      testID={props.testID}
      accessibilityLabel={props.label}
      placeholder={props.placeholder}
      value={props.value}
      onChange={({ value }) => props.onChange(value)}
      style={{
        width: 112,
        height: 36,
        paddingHorizontal: SPACE_3,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        color: p().ink,
        fontSize: CONTROL,
        placeholderColor: p().mutedInk,
      }}
      focusStyle={{ borderColor: p().focusRing }}
    />
  );
}

const LOG_LEVEL_LABELS: Record<string, string> = {
  error: "错误",
  warn: "警告",
  info: "信息",
  debug: "调试",
};

const ABOUT_LICENSES: readonly {
  testID: string;
  badgeTestID: string;
  name: string;
  description: string;
  badge: string;
  licensed: boolean;
}[] = [
  {
    testID: "about-license-genshin-db",
    badgeTestID: "about-license-genshin-db-badge",
    name: "theBowja/genshin-db",
    description: "游戏资料包的简体中文资料与成就版本数据。",
    badge: "MIT License",
    licensed: true,
  },
  {
    testID: "about-license-snap-metadata",
    badgeTestID: "about-license-snap-metadata-badge",
    name: "SnapHutaoRemasteringProject/Snap.Metadata",
    description: "角色、武器与圣遗物属性数值的校对参考。",
    badge: "MIT License",
    licensed: true,
  },
  {
    testID: "about-license-genshin-optimizer",
    badgeTestID: "about-license-genshin-optimizer-badge",
    name: "frzyc/genshin-optimizer",
    description: "角色配装与属性计算规则的参考。",
    badge: "MIT License",
    licensed: true,
  },
  {
    testID: "about-license-anime-game-data",
    badgeTestID: "about-license-anime-game-data-badge",
    name: "DimbreathBot/AnimeGameData",
    description: "游戏内文本与资源整理的参考。",
    badge: "数据致谢",
    licensed: false,
  },
  {
    testID: "about-license-auto-artifactarium",
    badgeTestID: "about-license-auto-artifactarium-badge",
    name: "auto-artifactarium",
    description: "内置抓包的协议定义与登录解密支持。",
    badge: "MIT License",
    licensed: true,
  },
];

const WINDOW_PRESETS = [
  { value: "1280x720", label: "1280 × 720", width: 1280, height: 720 },
  { value: "1920x1080", label: "1920 × 1080", width: 1920, height: 1080 },
] as const;

const CACHE_LIMIT_OPTIONS = [
  { value: "128", label: "128 MB" },
  { value: "256", label: "256 MB" },
  { value: "512", label: "512 MB" },
  { value: "1024", label: "1 GB" },
] as const;

function TabBar(props: { actions: SettingsActions }) {
  const tabs: readonly { key: TabKey; label: string }[] = [
    { key: "general", label: "常规" },
    { key: "update", label: "更新" },
    { key: "library", label: "资料库" },
    { key: "about", label: "关于" },
  ];
  return (
    <View testID="settings-tabs" style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
      <Tabs
        accessibilityLabel="设置页签"
        orientation="horizontal"
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-end",
          gap: SPACE_4,
        }}
      >
        {tabs.map((item) => (
          <Tab
            testID={`settings-tab-${item.key}`}
            selected={props.actions.tab() === item.key}
            onPress={() => props.actions.setTab(item.key)}
            style={{
              paddingTop: SPACE_2,
              gap: SPACE_2,
              alignItems: "stretch",
              borderRadius: RADIUS_CONTROL,
            }}
            hoverStyle={{ backgroundColor: p().control }}
            focusVisibleStyle={{
              outlineWidth: 2,
              outlineColor: p().focusRing,
              outlineStyle: "solid",
              outlineOffset: 1,
            }}
          >
            <Text
              style={{
                paddingHorizontal: SPACE_3,
                fontSize: CONTROL,
                fontWeight: props.actions.tab() === item.key ? "600" : "400",
                color: props.actions.tab() === item.key ? p().ink : p().mutedInk,
              }}
            >
              {item.label}
            </Text>
            <View
              testID={`settings-tab-indicator-${item.key}`}
              style={{
                height: 2,
                width: "100%",
                borderRadius: RADIUS_INDICATOR,
                backgroundColor: props.actions.tab() === item.key ? p().accent : "transparent",
              }}
            />
          </Tab>
        ))}
      </Tabs>
      <Hairline />
    </View>
  );
}

function GeneralTab(snap: () => SettingsSnapshot, actions: SettingsActions) {
  return (
    <View testID="settings-general" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <NoticeBanner testID="settings-notice" notice={snap().general.notice} />
      <SettingsCard testID="settings-card-appearance" title="外观与界面">
        <SettingsRow label="界面主题">
          <SegmentedControl
            label="界面主题"
            testID="theme-option"
            value={snap().general.theme}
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
            value={snap().general.sidebarCollapsed ? "collapsed" : "expanded"}
            options={[
              { value: "expanded", label: "展开" },
              { value: "collapsed", label: "仅图标" },
            ]}
            onChange={(value) => actions.setSidebarCollapsed(value === "collapsed")}
          />
        </SettingsRow>
        <Hairline />
        <SettingsRow label="语言">
          <View testID="settings-language">
            <Text style={{ fontSize: BODY, color: p().ink }}>简体中文</Text>
          </View>
        </SettingsRow>
      </SettingsCard>

      <SettingsCard testID="settings-card-startup" title="启动与窗口">
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <SettingsRow label="启动后行为">
            <View testID="startup-after-launch">
              <Text style={{ fontSize: BODY, color: p().ink }}>显示首页</Text>
            </View>
          </SettingsRow>
          <SettingsRow label="关闭窗口时">
            <SegmentedControl
              label="关闭窗口时"
              testID="startup-close"
              value={snap().general.closeBehavior}
              options={[
                { value: "quit", label: "退出应用" },
                { value: "tray", label: "最小化到托盘" },
              ]}
              onChange={(value) => actions.setCloseBehavior(value)}
            />
          </SettingsRow>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            {snap().general.closeBehavior === "tray"
              ? "关闭主窗口会隐藏到托盘，可在托盘菜单恢复或退出。"
              : "关闭主窗口即结束应用。"}
          </Text>
        </View>
        <Hairline />
        <SettingsRow label="窗口大小">
          <View
            testID="settings-window-size"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <SegmentedControl
              label="窗口大小预设"
              testID="window-size"
              value={`${snap().general.windowWidth}x${snap().general.windowHeight}`}
              options={WINDOW_PRESETS.map((preset) => ({
                value: preset.value,
                label: preset.label,
              }))}
              onChange={(value) => {
                const preset = WINDOW_PRESETS.find((item) => item.value === value);
                if (preset) actions.selectWindowSizePreset(preset.width, preset.height);
              }}
            />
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
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>自定义</Text>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>宽</Text>
              <SettingsInput
                testID="window-size-width-input"
                label="窗口宽度（像素）"
                placeholder="宽"
                value={actions.widthDraft()}
                onChange={actions.setWidthDraft}
              />
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>高</Text>
              <SettingsInput
                testID="window-size-height-input"
                label="窗口高度（像素）"
                placeholder="高"
                value={actions.heightDraft()}
                onChange={actions.setHeightDraft}
              />
              <Button
                testID="window-size-save"
                label="保存窗口大小"
                variant="secondary"
                onPress={actions.saveWindowSize}
              />
            </View>
            <Text testID="window-size-note" style={{ fontSize: BODY, color: p().mutedInk }}>
              默认 1920 × 1080，最小 760 × 600；保存后下次启动应用时生效，屏幕工作区较小时窗口会自动适配。
            </Text>
            <NoticeBanner testID="window-size-message" notice={snap().general.windowMessage} />
          </View>
        </SettingsRow>
        <Hairline />
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <SettingsRow label="开机自启">
            <ToggleSwitch
              testID="startup-launch-at-login"
              label="开机自启"
              checked={snap().general.login.enabled}
              onChange={actions.toggleLoginItem}
              disabled={snap().general.login.busy}
            />
          </SettingsRow>
          {snap().general.login.message ? (
            <NoticeBanner
              testID="startup-login-status"
              notice={snap().general.login.message}
            />
          ) : (
            <Text testID="startup-login-status" style={{ fontSize: BODY, color: p().mutedInk }}>
              {snap().general.login.statusText}
            </Text>
          )}
          <ActionRow>
            <Button
              testID="startup-login-refresh"
              label="刷新状态"
              variant="secondary"
              disabled={snap().general.login.busy}
              onPress={actions.requestLoginRefresh}
            />
          </ActionRow>
          <Text style={{ fontSize: META, color: p().mutedInk }}>
            切换回窗口或点击“刷新状态”时会重新读取系统登录项。
          </Text>
        </View>
        <Hairline />
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>管理员权限</Text>
          <Text style={{ fontSize: BODY, color: p().mutedInk }}>
            手动启动时若当前不是管理员，会通过 Windows UAC 提权重启；适合写入 Program Files 下的游戏目录。
          </Text>
          <SettingsRow label="以管理员身份启动">
            <ToggleSwitch
              testID="startup-launch-as-admin"
              label="以管理员身份启动"
              checked={snap().general.admin.enabled}
              onChange={actions.setLaunchAsAdmin}
              disabled={snap().general.admin.busy}
            />
          </SettingsRow>
          {snap().general.admin.notice ? (
            <NoticeBanner testID="startup-admin-status" notice={snap().general.admin.notice} />
          ) : (
            <Text testID="startup-admin-status" style={{ fontSize: BODY, color: p().mutedInk }}>
              {snap().general.admin.statusText}
            </Text>
          )}
          <ActionRow>
            <Button
              testID="startup-admin-restart"
              label="以管理员身份重启"
              variant="secondary"
              disabled={!snap().general.admin.canRestart}
              onPress={actions.retryLaunchAsAdmin}
            />
          </ActionRow>
        </View>
        <Hairline />
        <Button
          testID="settings-startup-learn-more-toggle"
          label={actions.learnMoreOpen() ? "收起了解更多" : "了解更多"}
          variant="ghost"
          expanded={actions.learnMoreOpen()}
          onPress={() => actions.setLearnMoreOpen(!actions.learnMoreOpen())}
        />
        {actions.learnMoreOpen() ? (
          <View
            testID="settings-startup-learn-more"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>开机自启</Text>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              隔离数据目录或开发宿主下不会注册系统登录项，需在真实数据目录的打包独立应用中使用。
            </Text>
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>管理员权限</Text>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              手动启动会保留原命令行参数与工作目录；已是管理员时不会重复提示，UAC 被拒绝或失败时保留当前普通权限实例且不会自动反复弹窗。
            </Text>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              开机自启登录项本身不提权：登录启动时保持普通权限，不会在登录时弹出 UAC；手动启动或点击“以管理员身份重启”才会请求管理员权限。游戏修复失败时的“以管理员身份重启启动器”提示与此开关共用同一套提权逻辑。
            </Text>
          </View>
        ) : null}
      </SettingsCard>

      <SettingsCard
        title="数据与缓存"
        description="数据目录包含数据库、缓存与日志，仅保存在本机。"
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <DetailRow label="数据库体积" testID="settings-database-size" value={snap().general.databaseSize} />
          <PathRow label="数据目录" testID="settings-data-directory" value={snap().general.dataDir} />
          <PathRow label="日志目录" testID="settings-log-directory" value={snap().general.logsDir} />
          <ActionRow>
            <Button
              testID="settings-open-data-directory"
              label="打开数据目录"
              variant="secondary"
              onPress={actions.openDataDirectory}
            />
            <Button
              testID="settings-open-log-directory"
              label="打开日志文件夹"
              variant="secondary"
              onPress={actions.openLogDirectoryInData}
            />
            <Button
              testID="settings-export-diagnostics"
              label="导出诊断包"
              variant="secondary"
              disabled={snap().general.exportBusy}
              onPress={actions.exportDiagnostics}
            />
          </ActionRow>
          <Text testID="settings-diagnostics-note" style={{ fontSize: BODY, color: p().mutedInk }}>
            诊断包包含最近日志与环境信息（版本、系统、数据目录体积、资料包版本、更新状态），保存位置由你选择。
          </Text>
          <NoticeBanner testID="settings-data-message" notice={snap().general.dataMessage} />
        </View>
      </SettingsCard>

      <SettingsCard title="高级选项">
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Button
            testID="settings-advanced-toggle"
            label={snap().general.advancedExpanded ? "收起高级选项" : "展开高级选项"}
            variant="secondary"
            expanded={snap().general.advancedExpanded}
            onPress={actions.toggleAdvanced}
          />
          {snap().general.advancedExpanded ? (
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>日志级别</Text>
              <SegmentedControl
                label="日志级别"
                testID="log-level"
                value={snap().general.logLevel}
                options={[
                  { value: "error", label: "错误" },
                  { value: "warn", label: "警告" },
                  { value: "info", label: "信息" },
                  { value: "debug", label: "调试" },
                ]}
                onChange={actions.setLogLevel}
              />
              <Text testID="settings-log-level-note" style={{ fontSize: BODY, color: p().mutedInk }}>
                {`当前：${LOG_LEVEL_LABELS[snap().general.logLevel] ?? snap().general.logLevel}。开发调试时可用环境变量覆盖此设置。`}
              </Text>
              {snap().general.advancedMessage ? (
                <View testID="settings-advanced-message" style={{ width: "100%", minWidth: 0 }}>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    {snap().general.advancedMessage?.message}
                  </Text>
                </View>
              ) : (
                <View testID="settings-advanced-message" style={{ width: 0, height: 0 }} />
              )}
              <ActionRow>
                <Button
                  testID="settings-advanced-open-logs"
                  label="打开日志文件夹"
                  variant="secondary"
                  onPress={actions.openLogDirectoryInAdvanced}
                />
                <Button
                  testID="settings-reset-update-state"
                  label="重置更新状态"
                  variant="secondary"
                  onPress={() => actions.setResetUpdateOpen(true)}
                />
              </ActionRow>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                重置更新状态只清除更新状态文件；已下载的安装包、数据库、日志与游戏文件都不受影响。正在下载时请在下载结束后再重置。
              </Text>
              <ConfirmDialog
                testID="update-state-reset-dialog"
                cancelTestID="update-state-reset-cancel"
                confirmTestID="update-state-reset-confirm"
                open={actions.resetUpdateOpen()}
                title="确认重置更新状态？"
                description="会删除更新状态文件，让启动器在下次启动时重新检查更新；已下载的安装包会保留，不会删除数据库、日志或游戏文件。"
                confirmLabel="重置更新状态"
                destructive={false}
                onCancel={() => actions.setResetUpdateOpen(false)}
                onConfirm={() => {
                  actions.setResetUpdateOpen(false);
                  actions.confirmResetUpdate();
                }}
              />
            </View>
          ) : null}
        </View>
      </SettingsCard>
    </View>
  );
}

function UpdateTab(snap: () => SettingsSnapshot, actions: SettingsActions) {
  const update = () => snap().update;
  return (
    <View testID="settings-updates" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      {update().available ? (
        <SettingsCard title="应用更新">
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
            <View testID="update-version">
              <Text style={{ fontSize: BODY, color: p().ink, fontVariant: ["tabular-nums"] }}>
                {`当前版本 ${snap().appVersion}`}
              </Text>
            </View>
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>更新通道</Text>
              <SegmentedControl
                label="更新通道"
                testID="update-channel"
                value={update().channel}
                options={[
                  { value: "stable", label: "稳定版" },
                  { value: "beta", label: "体验版" },
                ]}
                onChange={(value) => {
                  if (value === "beta") {
                    if (update().channel !== "beta") actions.setBetaOpen(true);
                  } else {
                    actions.requestUpdateChannel("stable");
                  }
                }}
              />
            </View>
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
              <Text style={{ fontSize: BODY, color: p().ink }}>应用自动检查</Text>
              <ToggleSwitch
                testID="update-auto-check"
                label="应用自动检查"
                checked={update().autoCheck}
                onChange={actions.toggleUpdateAutoCheck}
              />
            </View>
            <Text
              testID="update-status"
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: BODY,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {update().status}
            </Text>
            {update().phase === "downloading" ? (
              <View
                testID="update-progress"
                style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
              >
                <Text style={{ fontSize: BODY, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
                  {`已下载 ${formatMegabytes(update().downloadedBytes)} / ${formatMegabytes(update().totalBytes)}`}
                </Text>
                <Progress
                  value={
                    update().totalBytes > 0
                      ? Math.min(100, (update().downloadedBytes / update().totalBytes) * 100)
                      : 0
                  }
                  accessibilityLabel="更新下载进度"
                  style={{ width: "100%", minWidth: 0 }}
                  trackStyle={{
                    width: "100%",
                    height: 8,
                    borderRadius: RADIUS_INDICATOR,
                    backgroundColor: p().progressTrack,
                  }}
                  indicatorStyle={{ backgroundColor: p().accent, borderRadius: RADIUS_INDICATOR }}
                />
              </View>
            ) : null}
            {update().notesPreview ? (
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <ActionRow>
                  <Button
                    testID="update-notes-toggle"
                    label={update().notesExpanded ? "收起更新说明" : "展开更新说明"}
                    variant="secondary"
                    onPress={actions.toggleUpdateNotes}
                  />
                </ActionRow>
                {update().notesExpanded ? (
                  <View testID="update-notes" style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}>
                    <Text
                      style={{
                        fontSize: BODY,
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {update().notesPreview}
                    </Text>
                    <Text style={{ fontSize: META, color: p().mutedInk }}>
                      更新说明仅显示前 6 行。
                    </Text>
                  </View>
                ) : null}
              </View>
            ) : null}
            {updateActionsPresent(update()) ? (
              <ActionRow>
                {update().phase === "downloading" ? (
                  <Button
                    testID="update-cancel"
                    label="取消下载"
                    variant="secondary"
                    onPress={actions.cancelUpdate}
                  />
                ) : null}
                {update().phase === "ready" ? (
                  <Button
                    testID="update-install"
                    label="立即重启并更新"
                    variant="secondary"
                    onPress={() => actions.installUpdate(true)}
                  />
                ) : null}
                {update().phase === "ready" ? (
                  <Button
                    testID="update-install-on-quit"
                    label="退出后安装"
                    variant="secondary"
                    onPress={() => actions.installUpdate(false)}
                  />
                ) : null}
                {update().skipVersion ? (
                  <Button
                    testID="update-skip"
                    label="忽略此版本"
                    variant="secondary"
                    onPress={actions.skipUpdate}
                  />
                ) : null}
                {update().phase === "failed" && update().failureRequiresRelease ? (
                  <Button
                    testID="update-open-release"
                    label="打开发布页"
                    variant="secondary"
                    onPress={actions.openUpdateRelease}
                  />
                ) : null}
              </ActionRow>
            ) : null}
            <NoticeBanner testID="update-message" notice={update().message} />
            <ActionRow>
              <Button
                testID="update-check"
                label="检查更新"
                variant="secondary"
                disabled={!update().checkEnabled}
                onPress={actions.checkUpdate}
              />
            </ActionRow>
          </View>
        </SettingsCard>
      ) : (
        <SettingsCard title="应用更新" description="当前环境无法读取应用更新状态。">
          <View testID="update-version">
            <Text style={{ fontSize: BODY, color: p().ink, fontVariant: ["tabular-nums"] }}>
              {`当前版本 ${snap().appVersion}`}
            </Text>
          </View>
        </SettingsCard>
      )}
      {update().available && update().rollbackVersion ? (
        <SettingsCard title="版本回滚">
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
            <ActionRow>
              <Button
                testID="update-rollback"
                label={`回滚到 ${update().rollbackVersion ?? ""}`}
                variant="secondary"
                onPress={() => actions.setRollbackOpen(true)}
              />
            </ActionRow>
            <ConfirmDialog
              testID="update-rollback-dialog"
              cancelTestID="update-rollback-cancel"
              confirmTestID="update-rollback-accept"
              open={actions.rollbackOpen()}
              title={`回滚到 ${update().rollbackVersion ?? ""}？`}
              description="回滚会用上一版本替换当前程序并重启，不会改动游戏记录、设置或数据库。"
              confirmLabel="回滚"
              destructive={false}
              onCancel={() => actions.setRollbackOpen(false)}
              onConfirm={() => {
                actions.setRollbackOpen(false);
                actions.confirmRollback();
              }}
            />
          </View>
        </SettingsCard>
      ) : null}
      <SettingsCard
        title="游戏资料包"
        description="资料包会自动检查更新；需要立即检查时，可在资料库手动检查。"
      >
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          资料包自动检查开关位于「资料库」页，更新下载也只在资料库触发。
        </Text>
      </SettingsCard>
      <ConfirmDialog
        testID="update-beta-dialog"
        cancelTestID="update-beta-cancel"
        confirmTestID="update-beta-accept"
        open={actions.betaOpen()}
        title="切换到体验版通道？"
        description="体验版可能不稳定，遇到问题时可以回滚或切回稳定版；切回稳定版要等稳定版版本追上体验版。"
        confirmLabel="切换到体验版"
        destructive={false}
        onCancel={() => actions.setBetaOpen(false)}
        onConfirm={() => {
          actions.setBetaOpen(false);
          actions.confirmBetaChannel();
        }}
      />
    </View>
  );
}

function updateActionsPresent(update: SettingsSnapshot["update"]): boolean {
  return (
    update.phase === "downloading" ||
    update.phase === "ready" ||
    Boolean(update.skipVersion) ||
    (update.phase === "failed" && update.failureRequiresRelease)
  );
}

function formatMegabytes(bytes: number): string {
  const megabytes = bytes / (1024 * 1024);
  if (megabytes < 10) return `${megabytes.toFixed(1)} MB`;
  return `${Math.round(megabytes)} MB`;
}

function LibraryTab(snap: () => SettingsSnapshot, actions: SettingsActions) {
  const library = () => snap().library;
  return (
    <View testID="settings-library" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      {library().available ? (
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <SettingsCard title="游戏资料包">
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <DetailRow label="当前资料版本" testID="encyclopedia-version" value={library().version} />
              <DetailRow label="当前来源" testID="encyclopedia-source" value={library().source} />
              <DetailRow
                label="上次检查"
                testID="encyclopedia-checked-at"
                value={library().checkedAt}
              />
              {library().warning ? (
                <AlertBanner
                  testID="encyclopedia-warning"
                  tone="warning"
                  message={library().warning ?? ""}
                />
              ) : null}
              <View
                testID="settings-encyclopedia-preferences"
                style={{
                  width: "100%",
                  minWidth: 0,
                  flexDirection: "row",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: SPACE_3,
                }}
              >
                <Text style={{ fontSize: BODY, color: p().ink }}>资料包自动检查</Text>
                <ToggleSwitch
                  testID="encyclopedia-auto-check"
                  label="资料包自动检查"
                  checked={library().autoCheck}
                  onChange={actions.toggleEncyclopediaAutoCheck}
                />
              </View>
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
                  onPress={() => actions.setResetEncyclopediaOpen(true)}
                />
              </ActionRow>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                重置会删除已下载的资料包并回退到内置资料，不影响你的游戏记录与图片缓存。
              </Text>
              <NoticeBanner notice={library().refreshMessage} />
              <ConfirmDialog
                testID="encyclopedia-reset-dialog"
                cancelTestID="encyclopedia-reset-cancel"
                confirmTestID="encyclopedia-reset-confirm"
                open={actions.resetEncyclopediaOpen()}
                title="确认重置资料包缓存？"
                description="会删除已下载的资料包并回退到内置资料，不影响你的游戏记录与图片缓存。"
                confirmLabel="重置资料包缓存"
                onCancel={() => actions.setResetEncyclopediaOpen(false)}
                onConfirm={() => {
                  actions.setResetEncyclopediaOpen(false);
                  actions.performResetEncyclopedia();
                }}
              />
            </View>
          </SettingsCard>
          <SettingsCard title="图片缓存">
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
              <Text style={{ fontSize: CONTROL, color: p().ink, fontVariant: ["tabular-nums"] }}>
                {library().imageUsedText}
              </Text>
              <View testID="image-cache-progress" style={{ width: "100%", minWidth: 0 }}>
                <Progress
                  value={library().imageProgress}
                  accessibilityLabel="图片缓存占用"
                  style={{ width: "100%", minWidth: 0 }}
                  trackStyle={{
                    width: "100%",
                    height: 8,
                    borderRadius: RADIUS_INDICATOR,
                    backgroundColor: p().progressTrack,
                  }}
                  indicatorStyle={{ backgroundColor: p().accent, borderRadius: RADIUS_INDICATOR }}
                />
              </View>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>缓存空间上限</Text>
              <View style={{ flexDirection: "row", flexWrap: "wrap" }}>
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
              </View>
              <ActionRow>
                <Button
                  testID="image-cache-clear"
                  label="清理图片缓存"
                  variant="secondary"
                  disabled={!library().imageClearEnabled}
                  onPress={actions.clearImageCache}
                />
              </ActionRow>
              <NoticeBanner notice={library().imageMessage} />
            </View>
          </SettingsCard>
        </View>
      ) : (
        <Card style={{ width: "100%", minWidth: 0 }}>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>
            无法确定本机数据目录，游戏资料库不可用。
          </Text>
        </Card>
      )}
    </View>
  );
}

function AboutTab(snap: () => SettingsSnapshot) {
  return (
    <View testID="settings-about" style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <SettingsCard
        title="Genshin-Go"
        description="本地优先的原神记录与养成工作台：祈愿、成就、背包与养成数据保存在本机，无需登录即可使用。"
      >
        <View testID="about-version">
          <Text style={{ fontSize: META, color: p().mutedInk, fontVariant: ["tabular-nums"] }}>
            {`版本 ${snap().appVersion}`}
          </Text>
        </View>
      </SettingsCard>
      <SettingsCard
        title="开源许可与数据致谢"
        description="本应用的部分游戏资料与组件参考了以下社区项目，感谢原作者与贡献者；未标注许可的项目仅作数据来源致谢。"
      >
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          {ABOUT_LICENSES.map((entry) => (
            <View
              testID={entry.testID}
              style={{
                width: "100%",
                minWidth: 0,
                gap: SPACE_1,
                padding: SPACE_3,
                borderRadius: RADIUS_CONTROL,
                backgroundColor: p().control,
                borderWidth: 1,
                borderColor: p().border,
              }}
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
                <View style={{ flex: 1, minWidth: 0 }}>
                  <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
                    {entry.name}
                  </Text>
                </View>
                <PillBadge
                  testID={entry.badgeTestID}
                  label={entry.badge}
                  tone={entry.licensed ? "positive" : "neutral"}
                />
              </View>
              <Text style={{ fontSize: META, color: p().mutedInk }}>{entry.description}</Text>
            </View>
          ))}
        </View>
      </SettingsCard>
    </View>
  );
}

export function SettingsPage(props: { collapsed: boolean }) {
  const tab = signal<TabKey>("general");
  const snapshot = signal<SettingsSnapshot | null>(null);
  const draftsReady = signal(false);
  const widthDraft = signal("1920");
  const heightDraft = signal("1080");
  const learnMoreOpen = signal(false);
  const resetUpdateOpen = signal(false);
  const betaOpen = signal(false);
  const rollbackOpen = signal(false);
  const resetEncyclopediaOpen = signal(false);

  const apply = (next: SettingsSnapshot) => {
    const current = snapshot();
    if (current && next.revision < current.revision) return;
    snapshot.set(next);
    if (!draftsReady()) {
      draftsReady.set(true);
      widthDraft.set(String(next.general.windowWidth));
      heightDraft.set(String(next.general.windowHeight));
    }
  };

  const run = (action: Promise<SettingsSnapshot>) => {
    action.then((next) => apply(next)).catch(() => {});
  };

  const actions: SettingsActions = {
    tab: () => tab(),
    setTab: (next) => tab.set(next),
    widthDraft: () => widthDraft(),
    setWidthDraft: (value) => widthDraft.set(value),
    heightDraft: () => heightDraft(),
    setHeightDraft: (value) => heightDraft.set(value),
    learnMoreOpen: () => learnMoreOpen(),
    setLearnMoreOpen: (open) => learnMoreOpen.set(open),
    resetUpdateOpen: () => resetUpdateOpen(),
    setResetUpdateOpen: (open) => resetUpdateOpen.set(open),
    betaOpen: () => betaOpen(),
    setBetaOpen: (open) => betaOpen.set(open),
    rollbackOpen: () => rollbackOpen(),
    setRollbackOpen: (open) => rollbackOpen.set(open),
    resetEncyclopediaOpen: () => resetEncyclopediaOpen(),
    setResetEncyclopediaOpen: (open) => resetEncyclopediaOpen.set(open),
    setTheme: (theme) => run(NativeSettings.setTheme(theme)),
    setSidebarCollapsed: (collapsed) => run(NativeSettings.setSidebarCollapsed(collapsed)),
    setCloseBehavior: (behavior) => run(NativeSettings.setCloseBehavior(behavior)),
    selectWindowSizePreset: (width, height) => {
      NativeSettings.selectWindowSizePreset(width, height)
        .then((next) => {
          apply(next);
          widthDraft.set(String(next.general.windowWidth));
          heightDraft.set(String(next.general.windowHeight));
        })
        .catch(() => {});
    },
    saveWindowSize: () => {
      NativeSettings.saveWindowSize(widthDraft(), heightDraft())
        .then((next) => {
          apply(next);
          if (next.general.windowMessage?.tone === "accent") {
            widthDraft.set(String(next.general.windowWidth));
            heightDraft.set(String(next.general.windowHeight));
          }
        })
        .catch(() => {});
    },
    setLogLevel: (level) => run(NativeSettings.setLogLevel(level)),
    toggleAdvanced: () => run(NativeSettings.toggleAdvanced()),
    openDataDirectory: () => run(NativeSettings.openDataDirectory()),
    openLogDirectoryInData: () => run(NativeSettings.openLogDirectoryInData()),
    openLogDirectoryInAdvanced: () => run(NativeSettings.openLogDirectoryInAdvanced()),
    exportDiagnostics: () => run(NativeSettings.exportDiagnostics()),
    confirmResetUpdate: () => run(NativeSettings.confirmResetUpdate()),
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
      <If when={snapshot()}>
        {(snap) => {
          const narrow = () =>
            windowSize().width -
              (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
              1 <
            NARROW_CONTENT_WIDTH;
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
                  maxWidth: CONTENT_NARROW_MAX_WIDTH,
                  minWidth: 0,
                  padding: narrow() ? SPACE_3 : SPACE_7,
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
                    <Text
                      style={{
                        fontSize: PAGE_TITLE,
                        color: p().ink,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      系统设置
                    </Text>
                  </View>
                </View>
                <TabBar actions={actions} />
                <If when={actions.tab() === "general"}>
                  {GeneralTab(snap, actions)}
                </If>
                <If when={actions.tab() === "update"}>
                  {UpdateTab(snap, actions)}
                </If>
                <If when={actions.tab() === "library"}>
                  {LibraryTab(snap, actions)}
                </If>
                <If when={actions.tab() === "about"}>
                  {AboutTab(snap)}
                </If>
              </View>
            </Scroll>
          );
        }}
      </If>
    </View>
  );
}
