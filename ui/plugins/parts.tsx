//! Shared plugin management typography, inspector tabs and adaptive setting
//! grid used by the Plugins page and its screenshot/probe contracts.

import { Text, View, signal } from "nsh";
import type {
  BuiltinAgentSnapshot,
  InstalledPluginSnapshot,
  PluginLoadLogSnapshot,
  PluginSettingsPanelSnapshot,
  PluginSettingSnapshot,
  SkippedPluginDirSnapshot,
} from "genshin-go/native";
import {
  Hairline,
  Icon,
  ICON_SMALL,
  PillBadge,
  ProgressBar,
  PropertyRow,
  SelectControl,
  StatusChip,
  TextInput,
  ToggleSwitch,
  type StatusChipStatus,
} from "../design/components";
import { ICON_CHECK } from "../design/icons";
import {
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CARD_HEADING, CONTROL, META } from "../design/typography";

export type PluginBuiltin = BuiltinAgentSnapshot;
export type PluginItem = InstalledPluginSnapshot;
export type PluginPanel = PluginSettingsPanelSnapshot;
export type PluginSetting = PluginSettingSnapshot;
export type CatalogAsset = {
  name: string;
  version: string;
  sizeBytes: number;
  summary: string;
  status: string;
};
export type PluginLoadLog = PluginLoadLogSnapshot;
export type SkippedPluginDir = SkippedPluginDirSnapshot;

export function sourceLabel(source: string): string {
  switch (source) {
    case "builtin":
      return "内置";
    case "catalog":
      return "预置仓库";
    case "url":
      return "直链";
    default:
      return "本地";
  }
}

export function formatVersion(version: string): string {
  const trimmed = version.trim();
  if (!trimmed) return "—";
  return /^v/i.test(trimmed) ? trimmed : `v${trimmed}`;
}

export function formatSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function proxyChipStatus(state: string): StatusChipStatus {
  switch (state) {
    case "connected":
      return "done";
    case "version_mismatch":
    case "agent_stopped":
      return "warning";
    case "disconnected":
      return "pending";
    default:
      return "neutral";
  }
}

/** Six-state in-game proxy details projected from the native bridge snapshot. */
export function ProxyStatusPanel(props: { builtin: PluginBuiltin }) {
  const builtin = () => props.builtin;
  const protocolText = () => {
    const value = builtin().protocolVersion;
    if (!value) return "—";
    if (
      builtin().proxyState === "version_mismatch" &&
      builtin().expectedProtocolVersion &&
      value !== builtin().expectedProtocolVersion
    ) {
      return `${value}（支持 ${builtin().expectedProtocolVersion}）`;
    }
    return value;
  };
  return (
    <View
      testID="plugin-proxy-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <Text
        role="header"
        accessibilityLevel={3}
        style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
      >
        运行状态与协议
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
        <StatusChip
          testID="plugins-proxy-state"
          status={proxyChipStatus(builtin().proxyState)}
          label={builtin().stateLabel}
        />
        <Text
          testID="plugins-proxy-status-text"
          style={{ flex: 1, minWidth: 160, fontSize: META, color: p().mutedInk }}
        >
          {builtin().statusText}
        </Text>
      </View>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
        <PropertyRow
          label="代理版本"
          labelTestID="plugins-proxy-version-label"
          valueTestID="plugins-proxy-version"
          value={builtin().agentVersion || "—"}
        />
        <Hairline />
        <PropertyRow
          label="游戏版本"
          labelTestID="plugins-proxy-game-label"
          valueTestID="plugins-proxy-game"
          value={builtin().gameVersion || "—"}
        />
        <Hairline />
        <PropertyRow
          label="协议版本"
          labelTestID="plugins-proxy-protocol-label"
          valueTestID="plugins-proxy-protocol"
          value={protocolText()}
        />
        <Hairline />
        <PropertyRow
          label="写入权限"
          labelTestID="plugins-proxy-writable-label"
          valueTestID="plugins-proxy-writable"
          value={builtin().writable ? "可写" : "只读"}
        />
      </View>
    </View>
  );
}

function boolValue(raw: string): boolean {
  const value = raw.trim().toLowerCase();
  return value === "1" || value === "true" || value === "yes" || value === "on";
}

function sanitizeInteger(text: string): string {
  let output = "";
  for (const character of text) {
    if (
      (character >= "0" && character <= "9") ||
      (character === "-" && output.length === 0)
    ) {
      output += character;
    }
  }
  return output;
}

function sanitizeNumber(text: string): string {
  let output = "";
  let seenDot = false;
  for (const character of text) {
    if (character === "-" && output.length === 0) {
      output += character;
    } else if (character === "." && !seenDot) {
      seenDot = true;
      output += character;
    } else if (character >= "0" && character <= "9") {
      output += character;
    }
  }
  return output;
}

function validInteger(text: string): boolean {
  return /^-?\d+$/.test(text);
}

function validNumber(text: string): boolean {
  return /^-?(?:\d+\.?\d*|\.\d+)$/.test(text);
}

function NumericSetting(props: {
  dir: string;
  index: number;
  integer: boolean;
  entry: () => PluginSetting;
  onCommit: (value: string) => void;
}) {
  const draft = signal(props.entry().value);
  return (
    <TextInput
      testID={`plugin-setting-input-${props.dir}-${props.index}`}
      accessibilityLabel={props.entry().name}
      placeholder={props.integer ? "整数" : "数值"}
      value={draft()}
      onChange={({ value }) => {
        const next = props.integer ? sanitizeInteger(value) : sanitizeNumber(value);
        draft.set(next);
        const valid = props.integer ? validInteger(next) : validNumber(next);
        if (valid) props.onCommit(next);
      }}
      dense
      style={{ width: "100%", maxWidth: 180 }}
    />
  );
}

function TextSetting(props: {
  dir: string;
  index: number;
  placeholder: () => string;
  entry: () => PluginSetting;
  onCommit: (value: string) => void;
}) {
  const draft = signal(props.entry().value);
  return (
    <TextInput
      testID={`plugin-setting-input-${props.dir}-${props.index}`}
      accessibilityLabel={props.entry().name}
      placeholder={props.placeholder()}
      value={draft()}
      onChange={({ value }) => {
        draft.set(value);
        props.onCommit(value);
      }}
      dense
      style={{ width: "100%", maxWidth: 240 }}
    />
  );
}

function EnumSetting(props: {
  dir: string;
  index: number;
  entry: () => PluginSetting;
  onCommit: (value: string) => void;
}) {
  const entry = () => props.entry();
  return (
    <SelectControl
      dense
      label={entry().name}
      testID={`plugin-setting-select-${props.dir}-${props.index}`}
      menuTestID={`plugin-setting-popup-${props.dir}-${props.index}`}
      value={entry().value}
      options={entry().options.map((option, optionIndex) => ({
        value: option.value,
        label: option.label,
        testID: `plugin-setting-option-${props.dir}-${props.index}-${optionIndex}`,
      }))}
      onChange={props.onCommit}
      style={{ width: "100%", maxWidth: 220 }}
      menuWidth={220}
    />
  );
}

/** One flat parameter cell: visible name, description directly below and control. */
export function SettingCell(props: {
  dir: string;
  index: number;
  entry: () => PluginSetting;
  onCommit: (value: string) => void;
}) {
  const entry = () => props.entry();
  return (
    <View
      testID={`plugin-setting-${props.dir}-${props.index}`}
      style={{
        width: "100%",
        minWidth: 0,
        paddingVertical: SPACE_3,
        gap: SPACE_1,
        borderBottomWidth: 1,
        borderBottomColor: p().border,
      }}
    >
      <Text
        testID={`plugin-setting-name-${props.dir}-${props.index}`}
        style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}
      >
        {entry().name}
      </Text>
      <If when={(entry().description ?? "").length > 0}>
        <Text
          testID={`plugin-setting-description-${props.dir}-${props.index}`}
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {entry().description ?? ""}
        </Text>
      </If>
      <View style={{ width: "100%", minWidth: 0, paddingTop: SPACE_1 }}>
        <If when={entry().kind === "bool"}>
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: SPACE_2,
            }}
          >
            <ToggleSwitch
              compact
              testID={`plugin-setting-switch-${props.dir}-${props.index}`}
              label={entry().name}
              checked={boolValue(entry().value)}
              onChange={(checked) => props.onCommit(checked ? "1" : "0")}
            />
            <Text style={{ fontSize: META, color: p().mutedInk }}>
              {boolValue(entry().value) ? "已开启" : "已关闭"}
            </Text>
          </View>
        </If>
        <If when={entry().kind === "integer"}>
          <NumericSetting
            dir={props.dir}
            index={props.index}
            integer
            entry={entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={entry().kind === "number"}>
          <NumericSetting
            dir={props.dir}
            index={props.index}
            integer={false}
            entry={entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={entry().kind === "key"}>
          <TextSetting
            dir={props.dir}
            index={props.index}
            placeholder={() => "如 F1、Space、Num0"}
            entry={entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={entry().kind === "text"}>
          <TextSetting
            dir={props.dir}
            index={props.index}
            placeholder={() => "文本"}
            entry={entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={entry().kind === "enum"}>
          <EnumSetting
            dir={props.dir}
            index={props.index}
            entry={entry}
            onCommit={props.onCommit}
          />
        </If>
      </View>
    </View>
  );
}

/**
 * Adaptive flat parameter grid: measures the available inspector width and
 * lays out three columns on wide desktops, two at medium widths and one when
 * narrow. No nested cards are used; hairlines divide the flat rows.
 */
export function SettingsGrid(props: {
  dir: string;
  entries: () => PluginSetting[];
  onCommit: (section: string, value: string) => void;
}) {
  const width = signal(0);
  const columns = () => (width() >= 900 ? 3 : width() >= 560 ? 2 : 1);
  return (
    <View
      testID={`plugin-settings-grid-${props.dir}`}
      onLayout={(event) => {
        const measured = event.bounds.size.width;
        if (measured > 0 && Math.abs(measured - width()) > 0.5) width.set(measured);
      }}
      style={{
        width: "100%",
        minWidth: 0,
        display: "grid",
        gridTemplateColumns: `repeat(${columns()}, minmax(0, 1fr))`,
        columnGap: SPACE_4,
        rowGap: 0,
        alignItems: "stretch",
      }}
    >
      <Each of={props.entries()} key={(entry) => entry.section}>
        {(entry, index) => (
          <SettingCell
            dir={props.dir}
            index={index()}
            entry={entry}
            onCommit={(value) => {
              props.onCommit(entry().section, value);
            }}
          />
        )}
      </Each>
    </View>
  );
}

export function SettingsPanel(props: {
  dir: string;
  entries: () => PluginSetting[];
  onCommit: (section: string, value: string) => void;
}) {
  return (
    <View
      testID={`plugin-settings-panel-${props.dir}`}
      style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
    >
      <If
        when={props.entries().length === 0}
        else={
          <SettingsGrid
            dir={props.dir}
            entries={props.entries}
            onCommit={props.onCommit}
          />
        }
      >
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          该插件未声明可配置参数
        </Text>
      </If>
    </View>
  );
}

/** Permission, source, entry-file and upgrade policy details for one item. */
export function PluginInfoTab(props: {
  builtin: PluginBuiltin;
  builtinSelected: boolean;
  plugin: PluginItem | null;
}) {
  const detailPlugin = () => (props.builtinSelected ? null : props.plugin);
  const permissionText = () =>
    props.builtinSelected
      ? "随游戏注入加载，仅执行角色与圣遗物读取及穿戴命令。"
      : "以管理员权限注入游戏进程，随游戏启动加载。";
  return (
    <View
      testID="plugin-info-panel"
      style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
    >
      <If when={props.builtinSelected}>
        <ProxyStatusPanel builtin={props.builtin} />
        <Hairline />
      </If>
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
        <If
          when={detailPlugin()}
          else={
            <PropertyRow
              label="来源"
              labelTestID="plugin-info-source-label"
              valueTestID="plugin-info-source"
              value="第一方内置"
            />
          }
        >
          {(plugin) => (
            <>
              <If when={plugin().description}>
                <View
                  testID="plugin-info-description"
                  style={{ width: "100%", minWidth: 0, paddingBottom: SPACE_1 }}
                >
                  <Text
                    style={{
                      width: "100%",
                      minWidth: 0,
                      fontSize: BODY,
                      color: p().bodyInk,
                    }}
                  >
                    {plugin().description ?? ""}
                  </Text>
                </View>
              </If>
              <PropertyRow
                label="安装来源"
                labelTestID="plugin-info-source-label"
                valueTestID="plugin-info-source"
                value={sourceLabel(plugin().source)}
              />
            </>
          )}
        </If>
        <Hairline />
        <PropertyRow
          label="入口文件"
          labelTestID="plugin-info-entry-label"
          valueTestID="plugin-info-entry"
          value={
            props.builtinSelected
              ? "GenshinGoAgent.dll"
              : props.plugin?.entryFile || "—"
          }
        />
        <Hairline />
        <PropertyRow
          label="权限说明"
          labelTestID="plugin-info-permission-label"
          valueTestID="plugin-info-permission"
          value={permissionText()}
        />
        <Hairline />
        <PropertyRow
          label="升级保留策略"
          labelTestID="plugin-info-upgrade-label"
          valueTestID="plugin-info-upgrade"
          value="更新时替换程序文件并保留已保存的参数设置。"
        />
      </View>
    </View>
  );
}

function LoadedBadge() {
  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_1,
        flexShrink: 0,
      }}
    >
      <Icon markup={ICON_CHECK} color={p().positiveBadgeInk} size={ICON_SMALL} />
      <Text style={{ fontSize: META, color: p().mutedInk }}>已加载</Text>
    </View>
  );
}

/** Latest startup load log and skipped invalid plugin directories. */
export function PluginLoadLogTab(props: {
  log: () => PluginLoadLog | null;
  skipped: () => SkippedPluginDir[];
}) {
  const skipped = () =>
    props.skipped().length > 0 ? props.skipped() : props.log()?.skipped ?? [];
  return (
    <View
      testID="plugin-load-log"
      style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}
    >
      <If
        when={props.log()}
        else={
          <Text testID="plugin-load-log-empty" style={{ fontSize: BODY, color: p().mutedInk }}>
            尚无启动加载记录
          </Text>
        }
      >
        {(log) => (
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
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
                role="header"
                accessibilityLevel={3}
                style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
              >
                最近一次启动加载
              </Text>
              <Text
                testID="plugin-load-log-time"
                style={{
                  fontSize: META,
                  color: p().mutedInk,
                  fontVariant: ["tabular-nums"],
                }}
              >
                {log().recordedAt}
              </Text>
            </View>
            <If when={log().entries.length === 0}>
              <Text
                testID="plugin-load-log-no-entries"
                style={{ fontSize: BODY, color: p().mutedInk }}
              >
                本次启动未加载插件
              </Text>
            </If>
            <View style={{ width: "100%", minWidth: 0, gap: 0 }}>
              <Each of={log().entries} key={(entry) => `${entry.order}-${entry.dirName}`}>
                {(entry, index) => (
                  <View
                    testID={`plugin-load-entry-${index()}`}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      paddingVertical: SPACE_2,
                      gap: SPACE_1,
                      borderBottomWidth: 1,
                      borderBottomColor: p().border,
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
                          fontSize: META,
                          fontWeight: "600",
                          color: p().navActiveInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {`#${entry().order}`}
                      </Text>
                      <Text
                        style={{
                          flex: 1,
                          minWidth: 80,
                          fontSize: CONTROL,
                          fontWeight: "500",
                          color: p().ink,
                        }}
                      >
                        {entry().name}
                      </Text>
                      <LoadedBadge />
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
                      <Text
                        style={{
                          fontSize: META,
                          color: p().mutedInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {[
                          entry().version ? formatVersion(entry().version ?? "") : null,
                          entry().entryFile || null,
                          sourceLabel(entry().source),
                        ]
                          .filter((part) => part != null && part !== "")
                          .join(" · ")}
                      </Text>
                    </View>
                  </View>
                )}
              </Each>
            </View>
          </View>
        )}
      </If>
      <If when={skipped().length > 0}>
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
          <Hairline />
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
              role="header"
              accessibilityLevel={3}
              style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}
            >
              跳过的无效目录
            </Text>
            <PillBadge
              testID="plugin-load-skipped-count"
              label={`${skipped().length}`}
              tone="neutral"
            />
          </View>
          <View style={{ width: "100%", minWidth: 0, gap: 0 }}>
            <Each
              of={skipped()}
              key={(entry) => entry.dirName}
            >
              {(entry, index) => (
                <View
                  testID={`plugin-load-skipped-${index()}`}
                  style={{
                    width: "100%",
                    minWidth: 0,
                    paddingVertical: SPACE_2,
                    flexDirection: "row",
                    flexWrap: "wrap",
                    alignItems: "center",
                    gap: SPACE_2,
                    borderBottomWidth: 1,
                    borderBottomColor: p().border,
                  }}
                >
                  <Text
                    style={{
                      fontSize: BODY,
                      fontWeight: "500",
                      color: p().ink,
                    }}
                  >
                    {entry().dirName}
                  </Text>
                  <Text
                    style={{
                      flex: 1,
                      minWidth: 100,
                      fontSize: META,
                      color: p().mutedInk,
                    }}
                  >
                    {entry().reason}
                  </Text>
                </View>
              )}
            </Each>
          </View>
        </View>
      </If>
    </View>
  );
}

export function PluginSettingProgress(props: {
  busy: boolean;
  progress: number | null;
}) {
  return (
    <If when={props.busy || props.progress != null}>
      <View
        testID="plugins-get-progress"
        style={{
          width: "100%",
          minWidth: 0,
          gap: SPACE_2,
          padding: SPACE_3,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().border,
          backgroundColor: p().subtleCellBg,
        }}
      >
        <If
          when={props.progress != null}
          else={
            <Text
              testID="plugins-get-busy"
              role="status"
              accessibilityLiveRegion="polite"
              style={{ fontSize: BODY, color: p().mutedInk }}
            >
              正在下载并安装…
            </Text>
          }
        >
          <ProgressBar
            testID="plugins-get-progress-bar"
            title="正在下载并安装"
            value={Math.min(1, Math.max(0, (props.progress ?? 0) / 100))}
            valueLabel={`${Math.round(props.progress ?? 0)}%`}
          />
        </If>
      </View>
    </If>
  );
}
