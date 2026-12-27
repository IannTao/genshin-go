//! TSX plugin acquisition dialog: 680px three-tab preset catalog, direct link
//! and local ZIP importer with update comparison and optional progress.

import type { ViewRef } from "nsh";
import { Scroll, Text, View, signal } from "nsh";
import type { PluginsSnapshot } from "genshin-go/native";
import {
  AlertBanner,
  Button,
  ContentDialog,
  FormRow,
  NoticeBanner,
  PageTabs,
  PillBadge,
  StatusChip,
  TextInput,
} from "../design/components";
import {
  LABEL_SPINE,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_4,
} from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import { formatSize, PluginSettingProgress } from "./parts";

export interface AcquirePluginActions {
  reloadCatalog: () => void;
  installAsset: (index: number) => void;
  requestInstallUrl: () => void;
  installLocal: (source: string) => void;
  pickLocal: () => void;
  close: () => void;
}

export interface AcquirePluginsDialogProps {
  open: () => boolean;
  snapshot: () => PluginsSnapshot;
  urlDraft: () => string;
  setUrlDraft: (value: string) => void;
  localDraft: () => string;
  setLocalDraft: (value: string) => void;
  urlInstallControlRef?: (node: ViewRef | null) => void;
  actions: AcquirePluginActions;
}

type AcquireTab = "catalog" | "url" | "local";

const TABS = [
  { value: "catalog", label: "预置仓库" },
  { value: "url", label: "直链导入" },
  { value: "local", label: "本地 ZIP" },
] as const;

function alertNotice(snapshot: PluginsSnapshot) {
  const notice = snapshot.acquireNotice;
  if (!notice) return null;
  return notice.tone === "warning" || notice.tone === "danger" ? notice : null;
}

export function AcquirePluginsDialog(props: AcquirePluginsDialogProps) {
  const tab = signal<AcquireTab>("catalog");
  const urlError = signal("");
  const localError = signal("");
  const busy = () => props.snapshot().acquireBusy;
  const requestUrl = () => {
    const source = props.urlDraft().trim();
    if (source.length === 0) {
      urlError.set("请输入直链地址");
      return;
    }
    if (!/^https?:\/\/\S+$/i.test(source)) {
      urlError.set("请输入 http(s) 直链");
      return;
    }
    urlError.set("");
    props.actions.requestInstallUrl();
  };
  const requestLocal = () => {
    const source = props.localDraft().trim();
    if (source.length === 0) {
      localError.set("请选择本地 ZIP 压缩包");
      return;
    }
    localError.set("");
    props.actions.installLocal(props.localDraft());
  };
  return (
    <ContentDialog
      open={props.open()}
      title="获取插件"
      testID="plugins-get-dialog"
      cardTestID="plugins-get-card"
      closeTestID="plugins-get-close"
      closeLabel="关闭"
      width={680}
      onClose={props.actions.close}
    >
      <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
        <PageTabs
          label="获取插件方式"
          testIDPrefix="plugins-get-tab"
          value={tab()}
          options={TABS}
          onChange={(value) => {
            tab.set(value as AcquireTab);
            urlError.set("");
            localError.set("");
          }}
        />
        <PluginSettingProgress
          busy={busy()}
          progress={props.snapshot().acquireProgress ?? null}
        />
        <If when={alertNotice(props.snapshot())}>
          <NoticeBanner testID="plugins-get-notice" notice={alertNotice(props.snapshot())} />
        </If>
        <If when={tab() === "catalog"}>
          <Scroll
            testID="plugins-get-scroll"
            style={{
              width: "100%",
              minWidth: 0,
              minHeight: 0,
              maxHeight: 380,
              flexShrink: 1,
            }}
            contentStyle={{ width: "100%", minWidth: 0 }}
          >
            <View
              testID="plugins-catalog-area"
              style={{ width: "100%", minWidth: 0, gap: SPACE_1 }}
            >
              <If when={props.snapshot().catalog.state === "loading"}>
                <View style={{ width: "100%", paddingVertical: SPACE_4 }}>
                  <Text style={{ fontSize: BODY, color: p().mutedInk }}>
                    正在获取插件仓库…
                  </Text>
                </View>
              </If>
              <If when={props.snapshot().catalog.state === "failed"}>
                <View
                  style={{
                    width: "100%",
                    minWidth: 0,
                    gap: SPACE_2,
                    paddingVertical: SPACE_2,
                  }}
                >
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
                      disabled={busy()}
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
                <Text
                  style={{
                    fontSize: BODY,
                    color: p().mutedInk,
                    paddingVertical: SPACE_4,
                  }}
                >
                  预置插件仓库暂无可用压缩包
                </Text>
              </If>
              <Each
                of={props.snapshot().catalog.assets}
                key={(asset) => asset.name}
              >
                {(asset, index) => (
                  <View
                    testID={`plugins-asset-${index()}`}
                    style={{
                      width: "100%",
                      minWidth: 0,
                      paddingVertical: SPACE_3,
                      flexDirection: "row",
                      flexWrap: "wrap",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: SPACE_3,
                      borderBottomWidth: 1,
                      borderBottomColor: p().border,
                    }}
                  >
                    <View style={{ flex: 1, minWidth: 220, gap: SPACE_1 }}>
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
                          testID={`plugins-asset-name-${index()}`}
                          style={{
                            flexShrink: 1,
                            minWidth: 0,
                            fontSize: CONTROL,
                            fontWeight: "600",
                            color: p().ink,
                          }}
                        >
                          {asset().name}
                        </Text>
                        <If when={asset().status === "installed"}>
                          <StatusChip
                            testID={`plugins-asset-status-${index()}`}
                            status="done"
                            label="已安装"
                          />
                        </If>
                        <If when={asset().status === "update"}>
                          <PillBadge
                            testID={`plugins-asset-status-${index()}`}
                            label="覆盖更新"
                            tone="accent"
                          />
                        </If>
                      </View>
                      <Text
                        testID={`plugins-asset-meta-${index()}`}
                        style={{
                          width: "100%",
                          minWidth: 0,
                          fontSize: META,
                          color: p().mutedInk,
                          fontVariant: ["tabular-nums"],
                        }}
                      >
                        {`版本 ${asset().version || "—"} · ${formatSize(asset().sizeBytes)}`}
                      </Text>
                      <If when={asset().summary.length > 0}>
                        <Text
                          testID={`plugins-asset-summary-${index()}`}
                          style={{
                            width: "100%",
                            minWidth: 0,
                            fontSize: BODY,
                            color: p().bodyInk,
                          }}
                        >
                          {asset().summary}
                        </Text>
                      </If>
                    </View>
                    <Button
                      testID={`plugins-asset-install-${index()}`}
                      label={
                        asset().status === "update"
                          ? "覆盖更新"
                          : asset().status === "installed"
                            ? "重新安装"
                            : "下载安装"
                      }
                      variant="secondary"
                      disabled={busy()}
                      onPress={() => props.actions.installAsset(index())}
                    />
                  </View>
                )}
              </Each>
            </View>
          </Scroll>
        </If>
        <If when={tab() === "url"}>
          <View
            testID="plugins-url-area"
            style={{
              width: "100%",
              minWidth: 0,
              gap: SPACE_3,
              paddingTop: SPACE_2,
              paddingBottom: SPACE_2,
            }}
          >
            <FormRow
              label="直链地址"
              testID="plugins-url-field"
              labelTestID="plugins-url-label"
              error={urlError() || undefined}
            >
              <TextInput
                testID="plugins-url-input"
                accessibilityLabel="直链地址"
                placeholder="https://…/plugin.zip"
                value={props.urlDraft()}
                onChange={({ value }) => {
                  props.setUrlDraft(value);
                  urlError.set("");
                }}
                invalid={urlError().length > 0}
                style={{ maxWidth: 520 }}
              />
            </FormRow>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                gap: SPACE_2,
                paddingLeft: LABEL_SPINE + SPACE_3,
              }}
            >
              <Button
                testID="plugins-url-install"
                label="安装直链压缩包"
                variant="secondary"
                disabled={busy()}
                controlRef={props.urlInstallControlRef}
                onPress={requestUrl}
              />
            </View>
          </View>
        </If>
        <If when={tab() === "local"}>
          <View
            testID="plugins-local-area"
            style={{
              width: "100%",
              minWidth: 0,
              gap: SPACE_3,
              paddingTop: SPACE_2,
              paddingBottom: SPACE_2,
            }}
          >
            <FormRow
              label="本地路径"
              testID="plugins-local-field"
              labelTestID="plugins-local-label"
              error={localError() || undefined}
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
                  testID="plugins-local-input"
                  accessibilityLabel="本地路径"
                  placeholder="本地 .zip 压缩包路径"
                  value={props.localDraft()}
                  onChange={({ value }) => {
                    props.setLocalDraft(value);
                    localError.set("");
                  }}
                  invalid={localError().length > 0}
                  style={{ flex: 1, minWidth: 160, maxWidth: 360 }}
                />
                <Button
                  testID="plugins-local-pick"
                  label="选择 ZIP 文件"
                  variant="secondary"
                  disabled={busy()}
                  onPress={props.actions.pickLocal}
                />
              </View>
            </FormRow>
            <View
              style={{
                flexDirection: "row",
                flexWrap: "wrap",
                gap: SPACE_2,
                paddingLeft: LABEL_SPINE + SPACE_3,
              }}
            >
              <Button
                testID="plugins-local-install"
                label="安装本地压缩包"
                variant="secondary"
                disabled={busy()}
                onPress={requestLocal}
              />
            </View>
          </View>
        </If>
      </View>
    </ContentDialog>
  );
}
