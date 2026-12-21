//! TSX plugin management page: injection switches, built-in in-game agent,
//! installed plugin cards, acquisition dialog and dynamic configuration form.

import type { ViewRef } from "nsh";
import {
  Overlay,
  Scroll,
  Text,
  View,
  effect,
  lifecycle,
  reduceMotion,
  signal,
  windowSize,
} from "nsh";
import { Button as BaseButton, Input as BaseInput, Tooltip } from "nsh/base";
import {
  NativePlugins,
  type InstalledPluginSnapshot,
  type PluginBridgeNotice,
  type PluginSettingSnapshot,
  type PluginsSnapshot,
} from "genshin-go/native";
import {
  AlertBanner,
  Button,
  ConfirmDialog,
  Icon,
  PillBadge,
  ToggleSwitch,
} from "../design/components";
import {
  ICON_CHEVRON_DOWN,
  ICON_CHEVRON_UP,
  ICON_PUZZLE,
} from "../design/icons";
import {
  CONTENT_MAX_WIDTH,
  CONTROL_HEIGHT,
  NARROW_CONTENT_WIDTH,
  RADIUS_CONTROL,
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
import {
  BODY,
  CARD_HEADING,
  CONTROL,
  META,
  PAGE_TITLE,
} from "../design/typography";
import {
  AcquirePluginsDialog,
  type AcquirePluginActions,
} from "./AcquirePluginsDialog";

interface PluginsActions {
  openFolder: () => void;
  togglePlugin: (dirName: string) => void;
  deletePlugin: (dirName: string) => void;
  toggleSettings: (dirName: string) => void;
  updateSetting: (dirName: string, section: string, value: string) => void;
  requestMaster: (enabled: boolean) => void;
  cancelEnable: () => void;
  confirmEnable: () => void;
  requestDelete: (plugin: InstalledPluginSnapshot) => void;
  cancelDelete: () => void;
  confirmDelete: () => void;
  openAcquire: () => void;
  acquire: AcquirePluginActions;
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

function focusRing() {
  return {
    outlineWidth: 2,
    outlineColor: p().focusRing,
    outlineStyle: "solid" as const,
    outlineOffset: 1,
  };
}

function tooltipFor(text: string) {
  return (
    <Tooltip
      delay={150}
      placement="top"
      style={{
        paddingHorizontal: SPACE_2,
        paddingVertical: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        backgroundColor: p().tooltipBg,
      }}
    >
      <Text style={{ fontSize: META, color: p().tooltipInk }}>{text}</Text>
    </Tooltip>
  );
}

function boolValue(raw: string): boolean {
  const value = raw.trim().toLowerCase();
  return value === "1" || value === "true" || value === "yes" || value === "on";
}

function settingLabel(entry: PluginSettingSnapshot): string {
  return entry.description && entry.description.length > 0
    ? `${entry.name}：${entry.description}`
    : entry.name;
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

function NoticeBanner(props: {
  testID?: string;
  notice: PluginBridgeNotice | null | undefined;
}) {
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

function RiskCard(props: { state: () => PluginsSnapshot; actions: PluginsActions }) {
  return (
    <View
      testID="plugins-risk-card"
      style={{
        width: "100%",
        minWidth: 0,
        paddingHorizontal: SPACE_4,
        paddingVertical: SPACE_3,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().warningBorder,
        backgroundColor: p().warningBg,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_3,
      }}
    >
      <View
        style={{
          flex: 1,
          minWidth: 160,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <PillBadge label="风险提示" tone="warning" />
        <Text
          style={{
            flex: 1,
            minWidth: 120,
            fontSize: BODY,
            color: p().warningInk,
          }}
        >
          在游戏启动时注入插件需管理员权限，可能存在反作弊拦截或账号封禁风险，请谨慎开启。
        </Text>
      </View>
      <View
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
          flexShrink: 0,
        }}
      >
        <Text style={{ fontSize: CONTROL, color: p().ink }}>启用注入</Text>
        <ToggleSwitch
          testID="plugins-injection-switch"
          label="启用注入"
          checked={props.state().injectionEnabled}
          onChange={(checked) => props.actions.requestMaster(checked)}
        />
      </View>
    </View>
  );
}

function BuiltinAgentCard(props: {
  state: () => PluginsSnapshot;
  actions: PluginsActions;
}) {
  return (
    <View
      testID="plugins-builtin-agent"
      style={{
        width: "100%",
        minWidth: 0,
        paddingHorizontal: SPACE_4,
        paddingVertical: SPACE_3,
        gap: SPACE_1,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
    >
      <View
        testID="plugins-builtin-agent-header"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <View
          style={{ flex: 1, minWidth: 0 }}
          tooltip={tooltipFor(props.state().builtin.name)}
        >
          <Text
            testID="plugins-builtin-agent-name"
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: CARD_HEADING,
              fontWeight: "600",
              color: p().ink,
              numberOfLines: 1,
              textOverflow: "ellipsis",
            }}
          >
            {props.state().builtin.name}
          </Text>
        </View>
        <View style={{ flexShrink: 0 }}>
          <ToggleSwitch
            testID={`plugin-toggle-${props.state().builtin.dirName}`}
            label={`启用插件：${props.state().builtin.name}`}
            checked={props.state().builtin.enabled}
            disabled={!props.state().injectionEnabled}
            onChange={() => props.actions.togglePlugin(props.state().builtin.dirName)}
          />
        </View>
      </View>
      <View
        testID="plugins-builtin-agent-meta"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <PillBadge testID="plugins-builtin-agent-badge" label="内置" tone="accent" />
        <Text
          testID="plugins-builtin-agent-version"
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`v${props.state().builtin.version}`}
        </Text>
      </View>
      <View
        testID="plugins-builtin-agent-status"
        style={{ width: "100%", minWidth: 0 }}
      >
        <Text style={{ fontSize: BODY, color: p().ink }}>
          {props.state().builtin.statusText}
        </Text>
      </View>
      <Text
        testID="plugins-builtin-agent-description"
        style={{ width: "100%", minWidth: 0, fontSize: BODY, color: p().mutedInk }}
      >
        {props.state().builtin.description}
      </Text>
      <If when={!props.state().injectionEnabled}>
        <View
          testID="plugins-builtin-agent-guide"
          style={{ width: "100%", minWidth: 0 }}
        >
          <Text style={{ fontSize: BODY, color: p().warningInk }}>
            开启上方「启用注入」并重启游戏后，代理才会加载。
          </Text>
        </View>
      </If>
    </View>
  );
}

function NumericSetting(props: {
  dir: string;
  index: number;
  integer: boolean;
  entry: () => PluginSettingSnapshot;
  onCommit: (value: string) => void;
}) {
  const draft = signal(props.entry().value);
  return (
    <BaseInput
      testID={`plugin-setting-input-${props.dir}-${props.index}`}
      accessibilityLabel={settingLabel(props.entry())}
      placeholder={props.integer ? "整数" : "数值"}
      value={draft()}
      onChange={({ value }) => {
        const next = props.integer ? sanitizeInteger(value) : sanitizeNumber(value);
        draft.set(next);
        const valid = props.integer ? validInteger(next) : validNumber(next);
        if (valid) {
          props.onCommit(next);
        }
      }}
      style={{
        width: 68,
        height: 26,
        minWidth: 0,
        paddingHorizontal: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        color: p().ink,
        fontSize: BODY,
        placeholderColor: p().mutedInk,
        caretColor: p().ink,
      }}
      focusStyle={{ borderColor: p().focusRing }}
    />
  );
}

function TextSetting(props: {
  dir: string;
  index: number;
  placeholder: () => string;
  entry: () => PluginSettingSnapshot;
  onCommit: (value: string) => void;
}) {
  const draft = signal(props.entry().value);
  return (
    <BaseInput
      testID={`plugin-setting-input-${props.dir}-${props.index}`}
      accessibilityLabel={settingLabel(props.entry())}
      placeholder={props.placeholder()}
      value={draft()}
      onChange={({ value }) => {
        draft.set(value);
        props.onCommit(value);
      }}
      style={{
        width: 96,
        height: 26,
        minWidth: 0,
        paddingHorizontal: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        color: p().ink,
        fontSize: BODY,
        placeholderColor: p().mutedInk,
        caretColor: p().ink,
      }}
      focusStyle={{ borderColor: p().focusRing }}
    />
  );
}

function EnumSetting(props: {
  dir: string;
  index: number;
  entry: () => PluginSettingSnapshot;
  onCommit: (value: string) => void;
}) {
  const open = signal(false);
  const anchor = signal<ViewRef | null>(null);
  const currentLabel = () => {
    const entry = props.entry();
    const option = entry.options.find((item) => item.value === entry.value);
    return option ? option.label : entry.value;
  };
  return (
    <View style={{ minWidth: 0, flexShrink: 0 }}>
      <BaseButton
        ref={(node) => {
          anchor.set(node);
        }}
        testID={`plugin-setting-select-${props.dir}-${props.index}`}
        role="button"
        accessibilityLabel={settingLabel(props.entry())}
        accessibilityState={{ expanded: open() }}
        onPress={() => open.update((value) => !value)}
        style={{
          width: 140,
          height: 28,
          minWidth: 0,
          paddingHorizontal: SPACE_2,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: p().subtleCellBorder,
          backgroundColor: p().subtleCellBg,
        }}
        hoverStyle={{ backgroundColor: p().controlHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Text
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: BODY,
            color: p().ink,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {currentLabel()}
        </Text>
        <Icon markup={ICON_CHEVRON_DOWN} color={p().ink} size={16} />
      </BaseButton>
      <If when={open()}>
        <Overlay
          anchor={anchor()}
          placement="bottom"
          align="start"
          offset={4}
          onPressOutside={() => open.set(false)}
          onCancel={() => {
            if (open()) {
              open.set(false);
            }
          }}
        >
          <View
            testID={`plugin-setting-popup-${props.dir}-${props.index}`}
            style={{
              width: 180,
              padding: SPACE_1,
              gap: 2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().dialogSurface,
            }}
          >
            <Each of={props.entry().options} key={(option) => option.value}>
              {(option, optionIndex) => (
                <BaseButton
                  testID={`plugin-setting-option-${props.dir}-${props.index}-${optionIndex()}`}
                  role="button"
                  accessibilityLabel={option().label}
                  selected={props.entry().value === option().value}
                  accessibilityState={{
                    selected: props.entry().value === option().value,
                  }}
                  onPress={() => {
                    open.set(false);
                    props.onCommit(option().value);
                  }}
                  style={{
                    width: "100%",
                    minWidth: 0,
                    paddingHorizontal: SPACE_2,
                    paddingVertical: SPACE_1,
                    borderRadius: RADIUS_CONTROL,
                    borderWidth: 1,
                    borderColor: p().border,
                    backgroundColor:
                      props.entry().value === option().value
                        ? p().subtleBadgeBg
                        : p().card,
                    flexDirection: "row",
                    alignItems: "center",
                  }}
                  hoverStyle={{ backgroundColor: p().controlHoverBg }}
                  activeStyle={{ backgroundColor: p().buttonPressBg }}
                  focusVisibleStyle={focusRing()}
                >
                  <Text style={{ fontSize: META, color: p().ink, minWidth: 0 }}>
                    {option().label}
                  </Text>
                </BaseButton>
              )}
            </Each>
          </View>
        </Overlay>
      </If>
    </View>
  );
}

function SettingRow(props: {
  dir: string;
  index: number;
  entry: () => PluginSettingSnapshot;
  onCommit: (value: string) => void;
}) {
  return (
    <View
      testID={`plugin-setting-${props.dir}-${props.index}`}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 36,
        paddingHorizontal: SPACE_3,
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        gap: SPACE_2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
      }}
    >
      <Text style={{ flex: 1, minWidth: 0, fontSize: BODY, color: p().ink }}>
        {props.entry().name}
      </Text>
      <View style={{ flexShrink: 0, minWidth: 0 }}>
        <If when={props.entry().kind === "bool"}>
          <ToggleSwitch
            compact
            testID={`plugin-setting-switch-${props.dir}-${props.index}`}
            label={settingLabel(props.entry())}
            checked={boolValue(props.entry().value)}
            onChange={(checked) => props.onCommit(checked ? "1" : "0")}
          />
        </If>
        <If when={props.entry().kind === "integer"}>
          <NumericSetting
            dir={props.dir}
            index={props.index}
            integer
            entry={props.entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={props.entry().kind === "number"}>
          <NumericSetting
            dir={props.dir}
            index={props.index}
            integer={false}
            entry={props.entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={props.entry().kind === "key" || props.entry().kind === "text"}>
          <TextSetting
            dir={props.dir}
            index={props.index}
            placeholder={() =>
              props.entry().kind === "key" ? "如 F1、Space、Num0" : "文本"
            }
            entry={props.entry}
            onCommit={props.onCommit}
          />
        </If>
        <If when={props.entry().kind === "enum"}>
          <EnumSetting
            dir={props.dir}
            index={props.index}
            entry={props.entry}
            onCommit={props.onCommit}
          />
        </If>
      </View>
    </View>
  );
}

function PluginCard(props: {
  plugin: () => InstalledPluginSnapshot;
  state: () => PluginsSnapshot;
  actions: PluginsActions;
}) {
  const dirName = () => props.plugin().dirName;
  const panel = () =>
    props.state().settingsPanels.find((item) => item.dirName === dirName());
  return (
    <View
      testID={`plugin-card-${dirName()}`}
      style={{
        width: "100%",
        minWidth: 0,
        paddingHorizontal: SPACE_4,
        paddingVertical: SPACE_3,
        gap: SPACE_3,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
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
          gap: SPACE_4,
        }}
      >
        <View style={{ flex: 1, minWidth: 160, gap: SPACE_1 }}>
          <View
            style={{ width: "100%", minWidth: 0 }}
            tooltip={tooltipFor(props.plugin().name)}
          >
            <Text
              testID={`plugin-title-${dirName()}`}
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {props.plugin().name}
            </Text>
          </View>
          <If when={props.plugin().version || props.plugin().developer}>
            <View
              style={{
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <If when={props.plugin().version}>
                {(version) => <PillBadge label={version()} tone="neutral" />}
              </If>
              <If when={props.plugin().developer}>
                {(developer) => (
                  <Text style={{ fontSize: META, color: p().mutedInk, minWidth: 0 }}>
                    {developer()}
                  </Text>
                )}
              </If>
            </View>
          </If>
          <If when={props.plugin().description}>
            {(description) => (
              <Text style={{ width: "100%", minWidth: 0, fontSize: BODY, color: p().mutedInk }}>
                {description()}
              </Text>
            )}
          </If>
        </View>
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
            flexShrink: 0,
          }}
        >
          <BaseButton
            testID={`plugin-settings-toggle-${dirName()}`}
            role="button"
            accessibilityLabel="插件设置"
            expanded={props.plugin().settingsOpen}
            accessibilityState={{ expanded: props.plugin().settingsOpen }}
            onPress={() => props.actions.toggleSettings(dirName())}
            style={{
              minHeight: CONTROL_HEIGHT,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: props.plugin().settingsOpen ? p().navActiveBg : p().border,
              backgroundColor: props.plugin().settingsOpen ? p().navActiveBg : p().card,
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "center",
              gap: SPACE_1,
              transitionProperty: "background-color",
              transitionDuration: reduceMotion() ? 0 : 120,
            }}
            hoverStyle={{
              backgroundColor: props.plugin().settingsOpen
                ? p().navActiveBg
                : p().controlHoverBg,
            }}
            activeStyle={{ backgroundColor: p().buttonPressBg }}
            focusVisibleStyle={focusRing()}
          >
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: props.plugin().settingsOpen ? "600" : "400",
                color: props.plugin().settingsOpen ? p().navActiveInk : p().ink,
              }}
            >
              插件设置
            </Text>
            <Icon
              markup={props.plugin().settingsOpen ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN}
              color={props.plugin().settingsOpen ? p().navActiveInk : p().ink}
              size={16}
            />
          </BaseButton>
          <BaseButton
            testID={`plugin-delete-${dirName()}`}
            role="button"
            accessibilityLabel={`删除插件：${props.plugin().name}`}
            onPress={() => props.actions.requestDelete(props.plugin())}
            style={{
              minHeight: CONTROL_HEIGHT,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_2,
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().dangerBorder,
              backgroundColor: p().card,
              alignItems: "center",
              justifyContent: "center",
              transitionProperty: "background-color",
              transitionDuration: reduceMotion() ? 0 : 120,
            }}
            hoverStyle={{ backgroundColor: p().dangerBg }}
            activeStyle={{ backgroundColor: p().dangerBg }}
            focusVisibleStyle={focusRing()}
          >
            <Text style={{ fontSize: CONTROL, color: p().dangerInk }}>删除</Text>
          </BaseButton>
          <ToggleSwitch
            testID={`plugin-toggle-${dirName()}`}
            label={`启用插件：${props.plugin().name}`}
            checked={props.plugin().enabled}
            disabled={!props.state().injectionEnabled}
            onChange={() => props.actions.togglePlugin(dirName())}
          />
        </View>
      </View>
      <If when={props.plugin().settingsOpen}>
        <View
          testID={`plugin-settings-panel-${dirName()}`}
          style={{
            width: "100%",
            minWidth: 0,
            padding: SPACE_3,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: p().border,
            backgroundColor: p().surface,
          }}
        >
          <If
            when={(panel()?.entries.length ?? 0) === 0}
            else={
              <View
                testID={`plugin-settings-grid-${dirName()}`}
                style={{
                  width: "100%",
                  minWidth: 0,
                  display: "grid",
                  gridTemplateColumns:
                    windowSize().width < 640
                      ? "minmax(0, 1fr)"
                      : "repeat(auto-fit, minmax(320px, 1fr))",
                  gap: SPACE_2,
                }}
              >
                <Each of={panel()?.entries ?? []} key={(entry) => entry.section}>
                  {(entry, index) => (
                    <SettingRow
                      dir={dirName()}
                      index={index()}
                      entry={entry}
                      onCommit={(value) => {
                        props.actions.updateSetting(dirName(), entry().section, value);
                      }}
                    />
                  )}
                </Each>
              </View>
            }
          >
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              暂无可调整的参数
            </Text>
          </If>
        </View>
      </If>
    </View>
  );
}

function ManagementArea(props: {
  state: () => PluginsSnapshot;
  actions: PluginsActions;
}) {
  const hasPlugins = () => props.state().plugins.length > 0;
  return (
    <View
      testID="plugins-management-area"
      style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}
    >
      <View
        testID="plugins-toolbar"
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
          testID="plugins-get"
          label="获取插件"
          variant={hasPlugins() ? "primary" : "secondary"}
          onPress={props.actions.openAcquire}
        />
        <Button
          testID="plugins-open-folder"
          label="打开文件夹"
          variant="secondary"
          onPress={props.actions.openFolder}
        />
      </View>
      <View
        testID="plugins-list"
        style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
      >
        <If when={!hasPlugins()}>
          <View
            testID="plugins-empty-state"
            style={{
              width: "100%",
              minWidth: 0,
              padding: SPACE_6,
              gap: SPACE_2,
              alignItems: "center",
              borderRadius: RADIUS_CONTROL,
              borderWidth: 1,
              borderColor: p().border,
              backgroundColor: p().card,
            }}
          >
            <Icon markup={ICON_PUZZLE} color={p().mutedInk} size={24} />
            <Text style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}>
              暂未发现游戏插件
            </Text>
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              下载或导入压缩包，或把插件放入 Plugins 目录即可自动识别。
            </Text>
            <Button
              testID="plugins-empty-cta"
              label="获取插件"
              variant="primary"
              onPress={props.actions.openAcquire}
            />
          </View>
        </If>
        <Each of={props.state().plugins} key={(plugin) => plugin.dirName}>
          {(plugin) => (
            <PluginCard
              plugin={plugin}
              state={props.state}
              actions={props.actions}
            />
          )}
        </Each>
      </View>
    </View>
  );
}

function PluginsContent(props: {
  state: () => PluginsSnapshot;
  actions: PluginsActions;
}) {
  return (
    <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
      <RiskCard state={props.state} actions={props.actions} />
      <BuiltinAgentCard state={props.state} actions={props.actions} />
      <NoticeBanner testID="plugins-status" notice={props.state().status} />
      <If when={props.state().injectionEnabled}>
        <ManagementArea state={props.state} actions={props.actions} />
      </If>
    </View>
  );
}

export function PluginsPage(props: {
  active: () => boolean;
  collapsed: boolean;
}) {
  const snapshot = signal<PluginsSnapshot | null>(null);
  const enableConfirm = signal(false);
  const deleteTarget = signal<InstalledPluginSnapshot | null>(null);
  const acquireOpen = signal(false);
  const urlDraft = signal("");
  const localDraft = signal("");
  const draftsReady = signal(false);
  const lastPickedLocal = signal("");

  const apply = (next: PluginsSnapshot) => {
    const current = snapshot();
    if (current && next.revision < current.revision) return;
    snapshot.set(next);
    if (!draftsReady()) {
      draftsReady.set(true);
      urlDraft.set(next.acquireUrl);
      localDraft.set(next.acquireLocal);
      lastPickedLocal.set(next.acquireLocal);
      return;
    }
    if (next.acquireLocal !== lastPickedLocal()) {
      lastPickedLocal.set(next.acquireLocal);
      localDraft.set(next.acquireLocal);
    }
  };

  const run = (action: Promise<PluginsSnapshot>) => {
    action.then((next) => apply(next)).catch(() => {});
  };

  const actions: PluginsActions = {
    openFolder: () => run(NativePlugins.openFolder()),
    togglePlugin: (dirName) => run(NativePlugins.togglePlugin(dirName)),
    deletePlugin: (dirName) => run(NativePlugins.deletePlugin(dirName)),
    toggleSettings: (dirName) => run(NativePlugins.togglePluginSettings(dirName)),
    updateSetting: (dirName, section, value) =>
      run(NativePlugins.updatePluginSetting(dirName, section, value)),
    requestMaster: (enabled) => {
      if (enabled) {
        enableConfirm.set(true);
      } else {
        run(NativePlugins.setInjectionEnabled(false));
      }
    },
    cancelEnable: () => enableConfirm.set(false),
    confirmEnable: () => {
      enableConfirm.set(false);
      run(NativePlugins.setInjectionEnabled(true));
    },
    requestDelete: (plugin) => deleteTarget.set(plugin),
    cancelDelete: () => deleteTarget.set(null),
    confirmDelete: () => {
      const target = deleteTarget();
      deleteTarget.set(null);
      if (target) {
        run(NativePlugins.deletePlugin(target.dirName));
      }
    },
    openAcquire: () => {
      acquireOpen.set(true);
      run(NativePlugins.openGetPlugins());
    },
    acquire: {
      reloadCatalog: () => run(NativePlugins.reloadCatalog()),
      installAsset: (index) => run(NativePlugins.installCatalogAsset(index)),
      installUrl: (source) => run(NativePlugins.installFromUrl(source)),
      installLocal: (source) => run(NativePlugins.installFromLocal(source)),
      pickLocal: () => run(NativePlugins.pickLocalArchive()),
      close: () => {
        acquireOpen.set(false);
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

  return (
    <View style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}>
      <If
        when={snapshot()}
        else={
          <View
            testID="plugins-loading"
            style={{
              flex: 1,
              minHeight: 0,
              padding: SPACE_6,
            }}
          >
            <Text style={{ fontSize: BODY, color: p().mutedInk }}>
              正在读取插件状态…
            </Text>
          </View>
        }
      >
        {(state) => {
          const narrow = () =>
            windowSize().width -
              (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
              1 <
            NARROW_CONTENT_WIDTH;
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
                    maxWidth: CONTENT_MAX_WIDTH,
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
                      <Text style={{ fontSize: PAGE_TITLE, color: p().ink }}>
                        插件管理
                      </Text>
                    </View>
                  </View>
                  <PluginsContent state={state} actions={actions} />
                </View>
              </Scroll>
              <ConfirmDialog
                open={enableConfirm()}
                title="开启插件注入？"
                description="注入第三方插件需要管理员权限，可能触发反作弊检测或带来账号风险。"
                confirmLabel="开启注入"
                cancelLabel="取消"
                destructive
                testID="plugins-confirm-dialog"
                cancelTestID="plugins-confirm-cancel"
                confirmTestID="plugins-confirm-accept"
                onCancel={actions.cancelEnable}
                onConfirm={actions.confirmEnable}
              />
              <ConfirmDialog
                open={deleteTarget() !== null}
                title={`删除插件「${deleteTarget()?.name ?? "该插件"}」？`}
                description={`将从本机 Plugins 目录永久删除插件「${deleteTarget()?.name ?? "该插件"}」及其配套文件，已保存的插件设置也会一并移除。此操作不会影响游戏文件与其他插件。`}
                confirmLabel="删除插件"
                cancelLabel="取消"
                destructive
                testID="plugins-delete-dialog"
                cancelTestID="plugins-delete-cancel"
                confirmTestID="plugins-delete-confirm"
                onCancel={actions.cancelDelete}
                onConfirm={actions.confirmDelete}
              />
              <AcquirePluginsDialog
                open={acquireOpen()}
                snapshot={state}
                urlDraft={() => urlDraft()}
                setUrlDraft={(value) => urlDraft.set(value)}
                localDraft={() => localDraft()}
                setLocalDraft={(value) => localDraft.set(value)}
                actions={actions.acquire}
              />
            </>
          );
        }}
      </If>
    </View>
  );
}
