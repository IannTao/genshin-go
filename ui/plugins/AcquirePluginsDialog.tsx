//! TSX plugin acquisition dialog: preset catalog, direct link and local ZIP.

import { Scroll, Text, View } from "nsh";
import { Input as BaseInput } from "nsh/base";
import {
  AlertBanner,
  Button,
  ContentDialog,
} from "../design/components";
import {
  RADIUS_CONTROL,
  SPACE_1,
  SPACE_2,
  SPACE_3,
} from "../design/spacing";
import { p, type Tone } from "../design/tokens";
import { BODY, CONTROL } from "../design/typography";
import type { PluginsSnapshot } from "genshin-go/native";

export interface AcquirePluginActions {
  reloadCatalog: () => void;
  installAsset: (index: number) => void;
  installUrl: (source: string) => void;
  installLocal: (source: string) => void;
  pickLocal: () => void;
  close: () => void;
}

export interface AcquirePluginsDialogProps {
  open: boolean;
  snapshot: () => PluginsSnapshot;
  urlDraft: () => string;
  setUrlDraft: (value: string) => void;
  localDraft: () => string;
  setLocalDraft: (value: string) => void;
  actions: AcquirePluginActions;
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

function inputStyle() {
  return {
    width: "100%" as const,
    maxWidth: 520,
    height: 36,
    minWidth: 0,
    paddingHorizontal: SPACE_3,
    borderRadius: RADIUS_CONTROL,
    borderWidth: 1,
    borderColor: p().border,
    backgroundColor: p().card,
    color: p().ink,
    fontSize: CONTROL,
    placeholderColor: p().mutedInk,
    caretColor: p().ink,
  };
}

export function AcquirePluginsDialog(props: AcquirePluginsDialogProps) {
  return (
    <ContentDialog
      open={props.open}
      title="获取插件"
      testID="plugins-get-dialog"
      cardTestID="plugins-get-card"
      closeTestID="plugins-get-close"
      closeLabel="关闭"
      width={560}
      onClose={props.actions.close}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
        <If when={props.snapshot().acquireBusy || props.snapshot().acquireNotice}>
          <View
            testID="plugins-get-status"
            style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
          >
            <If when={props.snapshot().acquireBusy}>
              <Text
                testID="plugins-get-busy"
                style={{ fontSize: BODY, color: p().mutedInk }}
              >
                正在处理，请稍候…
              </Text>
            </If>
            <If when={props.snapshot().acquireNotice}>
              {(notice) => (
                <AlertBanner
                  testID="plugins-get-notice"
                  tone={noticeTone(notice().tone)}
                  message={notice().message}
                />
              )}
            </If>
          </View>
        </If>
        <Scroll
          testID="plugins-get-scroll"
          style={{
            width: "100%",
            minWidth: 0,
            minHeight: 0,
            maxHeight: 360,
            flexShrink: 1,
          }}
          contentStyle={{ width: "100%", minWidth: 0 }}
        >
          <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <View
            testID="plugins-catalog-area"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <View style={{ width: "100%", minWidth: 0 }}>
              <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
                预置插件仓库
              </Text>
            </View>
            <If when={props.snapshot().catalog.state === "loading"}>
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                正在获取插件仓库…
              </Text>
            </If>
            <If when={props.snapshot().catalog.state === "failed"}>
              <View style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}>
                <AlertBanner
                  testID="plugins-catalog-error"
                  tone="danger"
                  message="获取插件仓库失败，请检查网络后重试。"
                />
                <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
                  <Button
                    testID="plugins-catalog-retry"
                    label="重新获取"
                    variant="secondary"
                    disabled={props.snapshot().acquireBusy}
                    onPress={props.actions.reloadCatalog}
                  />
                </View>
              </View>
            </If>
            <If
              when={
                props.snapshot().catalog.state === "assets" &&
                props.snapshot().catalog.assets.length === 0
              }
            >
              <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                预置插件仓库暂无可用压缩包
              </Text>
            </If>
            <Each of={props.snapshot().catalog.assets} key="index">
              {(asset, index) => (
                <View
                  testID={`plugins-asset-${index()}`}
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
                  <Text style={{ flex: 1, minWidth: 0, fontSize: BODY, color: p().ink }}>
                    {asset().name}
                  </Text>
                  <Button
                    testID={`plugins-asset-install-${index()}`}
                    label="下载安装"
                    variant="secondary"
                    disabled={props.snapshot().acquireBusy}
                    onPress={() => props.actions.installAsset(index())}
                  />
                </View>
              )}
            </Each>
          </View>

          <View
            testID="plugins-url-area"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
              直链导入
            </Text>
            <BaseInput
              testID="plugins-url-input"
              accessibilityLabel="插件压缩包 http(s) 直链"
              placeholder="https://…/plugin.zip"
              value={props.urlDraft()}
              onChange={({ value }) => props.setUrlDraft(value)}
              style={inputStyle()}
              focusStyle={{ borderColor: p().focusRing }}
            />
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
              <Button
                testID="plugins-url-install"
                label="安装直链压缩包"
                variant="secondary"
                disabled={props.snapshot().acquireBusy}
                onPress={() => props.actions.installUrl(props.urlDraft())}
              />
            </View>
          </View>

          <View
            testID="plugins-local-area"
            style={{ width: "100%", minWidth: 0, gap: SPACE_2 }}
          >
            <Text style={{ fontSize: CONTROL, fontWeight: "600", color: p().ink }}>
              本地导入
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
              <BaseInput
                testID="plugins-local-input"
                accessibilityLabel="本地插件压缩包路径"
                placeholder="本地 .zip 压缩包路径"
                value={props.localDraft()}
                onChange={({ value }) => props.setLocalDraft(value)}
                style={{ ...inputStyle(), flex: 1, minWidth: 160 }}
                focusStyle={{ borderColor: p().focusRing }}
              />
              <Button
                testID="plugins-local-pick"
                label="选择 ZIP 文件"
                variant="secondary"
                disabled={props.snapshot().acquireBusy}
                onPress={props.actions.pickLocal}
              />
            </View>
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
              <Button
                testID="plugins-local-install"
                label="安装本地压缩包"
                variant="secondary"
                disabled={props.snapshot().acquireBusy}
                onPress={() => props.actions.installLocal(props.localDraft())}
              />
            </View>
          </View>
          </View>
        </Scroll>
      </View>
    </ContentDialog>
  );
}
