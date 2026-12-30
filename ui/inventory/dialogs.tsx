//! Inventory snapshot import and material-sync modal dialogs.

import { Text, View } from "nsh";
import {
  Button,
  FormRow,
  ModalDialog,
  NoticeBanner,
  PropertyRow,
  TextInput,
} from "../design/components";
import { RADIUS_CONTROL, SPACE_1, SPACE_2, SPACE_3 } from "../design/spacing";
import { p } from "../design/tokens";
import { BODY, CONTROL, META } from "../design/typography";
import type { PendingImportState } from "./query-state";
import type { InventoryBrowseResponse } from "genshin-go/native";
import type { InventoryNotice } from "./types";

export function ImportDialog(props: {
  open: boolean;
  path: string;
  pending: PendingImportState | null;
  message: InventoryNotice | null;
  onPathChange: (value: string) => void;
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
    <ModalDialog
      open={props.open}
      title="导入背包快照"
      testID="inventory-import-panel"
      cardTestID="inventory-import-card"
      cancelLabel="取消"
      cancelTestID="inventory-import-cancel"
      maxWidth={640}
      onCancel={props.onCancel}
    >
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
                  label="前往账号管理创建游戏 UID"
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
            <NoticeBanner notice={props.message} testID="inventory-import-message" />
          </View>
        )}
      </If>
      <If when={!metadata()}>
        <NoticeBanner notice={props.message} testID="inventory-import-message" />
      </If>
    </ModalDialog>
  );
}

export function SyncDialog(props: {
  open: boolean;
  uid: string | null;
  sync: InventoryBrowseResponse["sync"];
  syncing: boolean;
  message: InventoryNotice | null;
  onSync: () => void;
  onCancelSync: () => void;
  onClose: () => void;
}) {
  const available = () => props.sync?.available ?? false;
  return (
    <ModalDialog
      open={props.open}
      title="米游社材料同步"
      testID="inventory-sync-panel"
      cardTestID="inventory-sync-card"
      cancelLabel="关闭"
      cancelTestID="inventory-sync-close"
      maxWidth={480}
      onCancel={props.onClose}
    >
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
        <View style={{ width: "100%", minWidth: 0, gap: SPACE_3 }}>
          <Text
            testID="inventory-sync-status"
            style={{ fontSize: BODY, color: p().ink }}
          >
            {props.syncing ? "正在同步养成材料…" : "尚未同步。"}
          </Text>
          <NoticeBanner notice={props.message} testID="inventory-sync-message" />
          <PropertyRow
            variant="compact"
            label="同步目标"
            value={`UID ${props.sync?.accountUid ?? props.uid ?? ""}`}
          />
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
            <Button
              testID="inventory-sync-materials"
              label="开始材料同步"
              variant="secondary"
              disabled={props.syncing}
              onPress={props.onSync}
            />
            <If when={props.syncing}>
              <Button
                testID="inventory-sync-cancel"
                label="取消同步"
                variant="secondary"
                onPress={props.onCancelSync}
              />
            </If>
          </View>
        </View>
      </If>
    </ModalDialog>
  );
}
