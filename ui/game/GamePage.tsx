//! TSX Game Management page: overview bar, focus task strip, symmetric
//! maintenance matrix, filterable verify issues, collapsed fresh download and
//! expanded playtime analysis over the native Home/Game bridge.

import type { Signal } from "nsh";
import { Clipboard, Scroll, Text, View, effect, signal, windowSize } from "nsh";
import { Collapsible } from "nsh/base";
import {
  NativeHomeGame,
  type FreshInstallSnapshot,
  type HomeGameSnapshot,
  type InstallationSnapshot,
  type NoticeSnapshot,
  type PlaytimeSessionSnapshot,
  type PreloadTaskSnapshot,
  type UpdateTaskSnapshot,
  type VerifyIssueSnapshot,
  type VerifyReportSnapshot,
  type VerifyTaskSnapshot,
} from "genshin-go/native";
import {
  AlertBanner,
  Button,
  Card,
  CardHeading,
  ConfirmDialog,
  DataTable,
  DisclosureSection,
  EmptyState,
  FilterChip,
  FormRow,
  Hairline,
  HintTooltip,
  Icon,
  ICON_SMALL,
  IconButton,
  PageHeader,
  PillBadge,
  ProgressBar,
  SelectableButton,
  StatusChip,
  StatusDot,
  StepIndicator,
  SubtleCell,
  TextInput,
  type DataTableColumn,
  type StatusChipStatus,
  type StepIndicatorStep,
} from "../design/components";
import {
  ICON_COPY,
  ICON_FOLDER,
  ICON_REFRESH,
} from "../design/icons";
import {
  CONTENT_MAX_WIDTH,
  NARROW_CONTENT_WIDTH,
  OVERVIEW_SIX_COLUMN_WIDTH,
  OVERVIEW_TWO_COLUMN_WIDTH,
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
  META,
} from "../design/typography";
import { SPRING_DISCLOSURE } from "../design/motion";
import { pushNotification } from "../shell/notifications";
import { createHomeGameController } from "../home-game/store";

export interface GamePageProps {
  active: () => boolean;
  collapsed: boolean;
}

type InstallInfo = HomeGameSnapshot["install"];
type PlayInfo = HomeGameSnapshot["playtime"];
type TaskKind = "fresh" | "update" | "verify" | "preload";
type SessionFilter = "all" | "week" | "cross";
type IssueFilter = "all" | "missing" | "size_mismatch" | "hash_mismatch";

const UPDATE_STEPS: readonly StepIndicatorStep[] = [
  { label: "检查" },
  { label: "下载" },
  { label: "应用" },
  { label: "校验" },
];

const VERIFY_STEPS: readonly StepIndicatorStep[] = [
  { label: "校验" },
  { label: "下载修复" },
  { label: "应用修复" },
  { label: "重新校验" },
];

const PRELOAD_STEPS: readonly StepIndicatorStep[] = [
  { label: "检查" },
  { label: "预下载" },
  { label: "应用更新" },
  { label: "完成" },
];

const FRESH_STEPS: readonly StepIndicatorStep[] = [
  { label: "选择位置" },
  { label: "下载安装" },
  { label: "完成" },
];

function receiptTone(tone: string): Tone {
  switch (tone) {
    case "accent":
      return "accent";
    case "warning":
      return "warning";
    case "danger":
    case "negative":
      return "danger";
    default:
      return "neutral";
  }
}

function savedInvalid(ins: InstallationSnapshot): boolean {
  return ins.savedState === "invalid" || ins.savedError != null;
}

function formatSeconds(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0 分";
  if (seconds < 60) return "< 1 分";
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return hours === 0 ? `${rest} 分` : `${hours} 小时 ${rest} 分`;
}

function percentLabel(ratio: number): string {
  const safe = Number.isFinite(ratio) ? Math.min(1, Math.max(0, ratio)) : 0;
  return `${Math.round(safe * 100)}%`;
}

function phaseStatus(label: string): StatusChipStatus | null {
  if (label === "已完成" || label === "已安装" || label === "已就绪") return "done";
  if (label === "已失败" || label === "已中断") return "danger";
  if (label === "需要管理员权限" || label === "已过期") return "warning";
  if (
    label === "尚未检查" ||
    label === "尚未开始" ||
    label === "尚未校验" ||
    label === "已暂停" ||
    label === "待继续" ||
    label === "等待退出游戏" ||
    label === "已下载" ||
    label === "可安装" ||
    label === "已取消" ||
    label === "正在暂停" ||
    label === "正在暂停更新" ||
    label === "正在暂停校验" ||
    label === "正在暂停预下载"
  ) {
    return "pending";
  }
  return null;
}

function PhaseBadge(props: {
  label: string;
  testID?: string;
  textTestID?: string;
}) {
  const status = () => phaseStatus(props.label);
  return (
    <If
      when={status() != null}
      else={
        <PillBadge
          testID={props.testID}
          textTestID={props.textTestID}
          label={props.label}
          tone="accent"
        />
      }
    >
      {() => (
        <StatusChip
          testID={props.testID}
          textTestID={props.textTestID}
          label={props.label}
          status={status() ?? "neutral"}
        />
      )}
    </If>
  );
}

function InlineNoticeRow(props: {
  notice: NoticeSnapshot | null | undefined;
  testID?: string;
}) {
  const color = () => {
    const tone = props.notice?.tone;
    if (tone === "danger") return p().dangerInk;
    if (tone === "warning") return p().warningInk;
    return p().bodyInk;
  };
  return (
    <If when={props.notice}>
      {(notice) => (
        <Text
          testID={props.testID}
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color: color(),
            fontVariant: ["tabular-nums"],
          }}
        >
          {notice().message}
        </Text>
      )}
    </If>
  );
}

function WeightedButton(props: {
  baseID: string;
  label: string;
  primary: boolean;
  disabled?: boolean;
  icon?: string;
  onPress: () => void;
}) {
  return (
    <Button
      testID={`${props.baseID}-${props.primary ? "primary" : "secondary"}`}
      label={props.label}
      icon={props.icon}
      variant={props.primary ? "primary" : "secondary"}
      disabled={props.disabled}
      onPress={props.onPress}
    />
  );
}

function freshActive(fresh: FreshInstallSnapshot): boolean {
  return (
    fresh.phaseLabel !== "已完成" &&
    (fresh.homeVisible ||
      fresh.showPause ||
      fresh.showContinue ||
      fresh.phaseInterrupted ||
      fresh.showProgress)
  );
}

function freshStageIndex(fresh: FreshInstallSnapshot): number {
  if (fresh.phaseLabel === "已完成") return FRESH_STEPS.length;
  if (
    fresh.showStart ||
    fresh.showPause ||
    fresh.showContinue ||
    fresh.phaseInterrupted ||
    fresh.showProgress ||
    fresh.progressRatio > 0
  ) {
    return 1;
  }
  return 0;
}

interface FocusTaskModel {
  kind: TaskKind;
  title: string;
  badge: string;
  progressRatio: number;
  progressLabel: string;
  hasProgress: boolean;
  steps: readonly StepIndicatorStep[];
  stageIndex: number;
  message: string;
  danger: boolean;
  warning: boolean;
}

function focusTaskFor(snap: HomeGameSnapshot): FocusTaskModel | null {
  const ins = snap.installation;
  if (!snap.install.available) return null;
  if (savedInvalid(ins)) return null;
  const install = snap.install;
  const verify = install.verify;
  const verifyCompleteIssues =
    verify.phaseLabel === "已完成" && !verify.cleanVisible && verify.showRepair;
  if (verify.homeVisible && !verifyCompleteIssues) {
    const danger = verify.notice?.tone === "danger";
    const warning = verify.needsElevation || verify.notice?.tone === "warning";
    const repairLabel = verify.repairProgressLabel;
    const scanLabel = verify.scanProgressLabel;
    const completed = verify.cleanVisible || verify.showRepair || verify.showResume;
    const label = completed
      ? percentLabel(verify.progressRatio)
      : repairLabel !== ""
        ? repairLabel
        : scanLabel;
    return {
      kind: "verify",
      title: "校验并修复游戏文件",
      badge: verify.badgeVisible ? verify.phaseLabel : "处理中",
      progressRatio: verify.progressRatio,
      progressLabel: verify.needsElevation ? "" : label,
      hasProgress:
        !verify.needsElevation &&
        (verify.scanProgressVisible ||
          verify.repairProgressVisible ||
          verify.progressRatio > 0),
      steps: VERIFY_STEPS,
      stageIndex: verify.stageIndex,
      message: verify.needsElevation ? "" : (verify.notice?.message ?? ""),
      danger,
      warning,
    };
  }
  const update = install.update;
  if (update.homeVisible) {
    const danger = update.notice?.tone === "danger";
    const warning = update.needsElevation || update.notice?.tone === "warning";
    return {
      kind: "update",
      title: "增量更新",
      badge: update.phaseLabel,
      progressRatio: update.progressRatio,
      progressLabel: update.needsElevation
        ? ""
        : update.progressLabel !== ""
          ? update.progressLabel
          : percentLabel(update.progressRatio),
      hasProgress: !update.needsElevation && (update.showProgress || update.progressRatio > 0),
      steps: UPDATE_STEPS,
      stageIndex: update.stageIndex,
      message: update.needsElevation ? "" : (update.notice?.message ?? ""),
      danger,
      warning,
    };
  }
  const preload = install.preload;
  if (preload.homeVisible) {
    const danger = preload.notice?.tone === "danger";
    const warning = preload.needsElevation || preload.notice?.tone === "warning";
    return {
      kind: "preload",
      title: "预下载更新",
      badge: preload.badgeVisible ? preload.phaseLabel : "处理中",
      progressRatio: preload.progressRatio,
      progressLabel: preload.needsElevation
        ? ""
        : preload.progressLabel !== ""
          ? preload.progressLabel
          : percentLabel(preload.progressRatio),
      hasProgress: !preload.needsElevation && (preload.showProgress || preload.progressRatio > 0),
      steps: PRELOAD_STEPS,
      stageIndex: preload.stageIndex,
      message: preload.needsElevation ? "" : (preload.notice?.message ?? ""),
      danger,
      warning,
    };
  }
  if (freshActive(install.fresh) && (ins.ready || ins.savedState === "none")) {
    const fresh = install.fresh;
    const danger = fresh.phaseInterrupted || fresh.notice?.tone === "danger";
    const warning = !danger && fresh.notice?.tone === "warning";
    return {
      kind: "fresh",
      title: "下载国服官服",
      badge: fresh.phaseLabel,
      progressRatio: fresh.progressRatio,
      progressLabel:
        fresh.progressLabel !== "" ? fresh.progressLabel : percentLabel(fresh.progressRatio),
      hasProgress: fresh.showProgress && fresh.progressRatio > 0,
      steps: FRESH_STEPS,
      stageIndex: freshStageIndex(fresh),
      message: fresh.phaseInterrupted ? fresh.phaseMessageGame : (fresh.notice?.message ?? fresh.phaseMessageGame),
      danger,
      warning,
    };
  }
  return null;
}

function needsElevationKind(install: InstallInfo): TaskKind | null {
  if (install.verify.needsElevation) return "verify";
  if (install.update.needsElevation) return "update";
  if (install.preload.needsElevation) return "preload";
  return null;
}

function updatePrimaryAction(update: UpdateTaskSnapshot, primaryKey: string): string {
  if (primaryKey !== "update") return "";
  if (update.showContinue) return "continue";
  if (update.showCheck) return "check";
  return "";
}

function verifyPrimaryAction(verify: VerifyTaskSnapshot, primaryKey: string): string {
  if (primaryKey !== "verify") return "";
  if (verify.showRepair) return "repair";
  if (verify.showResume) return "resume";
  if (verify.showStart) return "start";
  return "";
}

function preloadPrimaryAction(preload: PreloadTaskSnapshot, primaryKey: string): string {
  if (primaryKey !== "preload") return "";
  if (preload.canInstall) return "install";
  if (preload.canContinue) return "continue";
  if (preload.canStartDownload) return "start";
  if (preload.canCheck) return "check";
  return "";
}

function freshPrimaryAction(fresh: FreshInstallSnapshot, primaryKey: string): string {
  if (primaryKey === "pickInstall" && fresh.canPick) return "pick";
  if (primaryKey === "install" && fresh.showStart) return "start";
  return "";
}

function FocusTaskStrip(props: {
  snap: () => HomeGameSnapshot;
}) {
  const task = () => focusTaskFor(props.snap());
  const dotTone = () => {
    const current = task();
    if (current === null) return "accent";
    if (current.danger) return "danger";
    if (current.warning) return "warning";
    return "accent";
  };
  const progressTone = () => {
    const current = task();
    if (current === null) return "accent";
    if (current.danger) return "danger";
    if (current.warning) return "warning";
    return "accent";
  };
  const messageColor = () => {
    const current = task();
    if (current === null) return p().bodyInk;
    if (current.danger) return p().dangerInk;
    if (current.warning) return p().warningInk;
    return p().bodyInk;
  };
  return (
    <If when={task()}>
      {(model) => (
        <Card
          testID="game-focus-task"
          style={{
            width: "100%",
            minWidth: 0,
            gap: SPACE_3,
            alignItems: "stretch",
            padding: SPACE_4,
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
            <StatusDot testID="game-focus-dot" tone={dotTone()} size={8} />
            <CardHeading testID="game-focus-title">{model().title}</CardHeading>
            <PhaseBadge
              testID="game-focus-badge"
              textTestID="game-focus-badge-text"
              label={model().badge}
            />
          </View>
          <If when={model().hasProgress}>
            <ProgressBar
              testID="game-focus-progress"
              value={model().progressRatio}
              tone={progressTone()}
              title="进度"
              valueLabel={percentLabel(model().progressRatio)}
            />
          </If>
          <If when={model().progressLabel !== ""}>
            <Text
              testID="game-focus-readout"
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: CONTROL,
                color: p().ink,
                fontVariant: ["tabular-nums"],
              }}
            >
              {model().progressLabel}
            </Text>
          </If>
          <StepIndicator
            testID="game-focus-steps"
            label={`${model().title}阶段`}
            steps={model().steps}
            current={model().stageIndex}
          />
          <If when={model().message !== ""}>
            <Text
              testID="game-focus-message"
              style={{
                width: "100%",
                minWidth: 0,
                fontSize: BODY,
                color: messageColor(),
                fontVariant: ["tabular-nums"],
              }}
            >
              {model().message}
            </Text>
          </If>
        </Card>
      )}
    </If>
  );
}

function PathTooltip(props: { children: string }) {
  return (
    <HintTooltip
      label={props.children}
      placement="bottom"
      maxWidth={560}
      tabular
    />
  );
}

function MetaField(props: {
  label: string;
  value: string;
  testID?: string;
  valueTestID?: string;
  color?: string;
  numeric?: boolean;
}) {
  return (
    <View
      testID={props.testID}
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: SPACE_2,
        minWidth: 0,
      }}
    >
      <Text style={{ fontSize: META, color: p().mutedInk }}>{props.label}</Text>
      <Text
        testID={props.valueTestID}
        style={{
          minWidth: 0,
          fontSize: BODY,
          fontWeight: "500",
          color: props.color ?? p().ink,
          fontVariant: props.numeric === false ? undefined : ["tabular-nums"],
        }}
      >
        {props.value}
      </Text>
    </View>
  );
}

function DirectoryRecoveryPanel(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  manualDir: Signal<string>;
  primaryAction: string;
}) {
  const ins = () => props.snap().installation;
  const invalid = () => savedInvalid(ins());
  const candidates = () => ins().candidates;
  const candidatePrimary = () => candidates().length > 0;
  const manualPrimary = () => candidates().length === 0;
  const versionMeta = (version: string) => (version === "" ? undefined : `客户端版本 ${version}`);
  return (
    <View
      testID="game-directory-recovery"
      style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_4 }}
    >
      <If when={invalid() && ins().savedError != null}>
        <AlertBanner
          testID="game-directory-invalid-banner"
          tone="danger"
          message={ins().savedError?.message ?? ""}
        />
      </If>
      <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_3 }}>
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
          <View style={{ flex: 1, minWidth: 160 }}>
            <Text
              style={{
                fontSize: CONTROL,
                fontWeight: "600",
                color: p().ink,
              }}
            >
              本机探测到的安装目录
            </Text>
          </View>
          <Button
            testID="game-directory-rediscover"
            label="重新查找"
            icon={ICON_REFRESH}
            variant="ghost"
            onPress={() => props.apply(NativeHomeGame.rediscoverDirectories())}
          />
        </View>
        <If
          when={candidates().length > 0}
          else={
            <Text
              testID="game-directory-no-candidates"
              style={{ fontSize: BODY, color: p().mutedInk }}
            >
              未探测到本机游戏目录
            </Text>
          }
        >
          <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
            <Each of={candidates()} key={(candidate) => candidate.path}>
              {(candidate, index) => (
                <SelectableButton
                  testID={`game-directory-candidate-${index()}`}
                  label={candidate().path}
                  meta={versionMeta(candidate().version)}
                  selected={ins().selectedCandidate === candidate().path}
                  fullWidth
                  align="start"
                  onPress={() =>
                    props.apply(NativeHomeGame.selectCandidate(candidate().path))
                  }
                />
              )}
            </Each>
            <View style={{ width: "100%", minWidth: 0, flexDirection: "row", flexWrap: "wrap", gap: SPACE_2 }}>
              <Button
                testID="game-directory-confirm"
                label="确认使用选中目录"
                variant={candidatePrimary() && props.primaryAction === "confirm" ? "primary" : "secondary"}
                disabled={!ins().canConfirmCandidate}
                onPress={() => props.apply(NativeHomeGame.confirmCandidate())}
              />
            </View>
          </View>
        </If>
      </View>
      <Hairline />
      <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_3 }}>
        <Text
          style={{
            fontSize: CONTROL,
            fontWeight: "600",
            color: p().ink,
          }}
        >
          浏览或手动指定
        </Text>
        <FormRow
          label="目录路径"
          testID="game-directory-field"
          labelTestID="game-directory-label"
          error={ins().manualError?.message ?? ""}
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
              testID="game-directory"
              accessibilityLabel="目录路径"
              placeholder="游戏目录（含 YuanShen.exe）"
              value={props.manualDir()}
              invalid={ins().manualError != null}
              onChange={({ value }) => props.manualDir.set(value)}
              style={{ flex: 1, minWidth: 200, maxWidth: 520 }}
            />
            <Button
              testID="game-directory-browse"
              label="选择游戏目录"
              variant="secondary"
              disabled={ins().picking}
              onPress={() => props.apply(NativeHomeGame.pickGameDirectory())}
            />
          </View>
        </FormRow>
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            flexWrap: "wrap",
            gap: SPACE_2,
          }}
        >
          <Button
            testID="game-directory-use"
            label="使用此目录"
            variant={manualPrimary() && props.primaryAction === "manual" ? "primary" : "secondary"}
            onPress={() => props.apply(NativeHomeGame.useDirectory(props.manualDir()))}
          />
          <Button
            testID="game-directory-cancel"
            label="取消"
            variant="secondary"
            onPress={() => props.apply(NativeHomeGame.toggleDirectoryEditing())}
          />
        </View>
      </View>
    </View>
  );
}

function OverviewCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  manualDir: Signal<string>;
  firstUse: () => boolean;
  onCopy: () => void;
  panelPrimaryAction: () => string;
}) {
  const ins = () => props.snap().installation;
  const invalid = () => savedInvalid(ins());
  const editing = () => ins().editing;
  const status = () => {
    if (ins().ready) return "done" as StatusChipStatus;
    if (invalid()) return "danger" as StatusChipStatus;
    return "pending" as StatusChipStatus;
  };
  const statusLabel = () => {
    if (ins().ready) return "已就绪";
    if (invalid()) return "目录已失效";
    return "未配置目录";
  };
  const pathText = () => {
    if (ins().savedPath !== "") return ins().savedPath;
    return "尚未选择默认目录";
  };
  const showToggle = () => {
    if (editing()) return true;
    if (ins().ready || ins().savedState === "valid") return true;
    if (props.firstUse()) return false;
    return ins().savedState === "none" && !invalid();
  };
  const toggleLabel = () => (editing() ? "收起目录设置" : "更换目录");
  return (
    <Card
      testID="game-directory-card"
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        alignItems: "stretch",
        padding: SPACE_4,
      }}
    >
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
        <View
          style={{
            flex: 1,
            minWidth: 180,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_2,
          }}
        >
          <CardHeading testID="game-directory-heading">安装与目录</CardHeading>
          <StatusChip
            testID="game-directory-status"
            textTestID="game-directory-status-text"
            label={statusLabel()}
            status={status()}
          />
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
          <If when={ins().ready}>
            <Button
              testID="game-open-directory"
              label="打开目录"
              icon={ICON_FOLDER}
              variant="outline"
              onPress={() => props.apply(NativeHomeGame.openDirectory())}
            />
          </If>
          <If when={showToggle()}>
            <Button
              testID="game-directory-toggle"
              label={toggleLabel()}
              variant="secondary"
              expanded={editing()}
              onPress={() => props.apply(NativeHomeGame.toggleDirectoryEditing())}
            />
          </If>
        </View>
      </View>
      <View
        testID="game-directory-path-row"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <Icon
          markup={ICON_FOLDER}
          color={invalid() ? p().dangerInk : p().mutedInk}
          size={ICON_SMALL}
        />
        <Text
          testID="game-directory-path"
          tooltip={<PathTooltip>{pathText()}</PathTooltip>}
          style={{
            flex: 1,
            minWidth: 160,
            fontSize: CONTROL,
            fontWeight: "500",
            color: invalid()
              ? p().dangerInk
              : ins().savedPath === ""
                ? p().mutedInk
                : p().ink,
            fontVariant: ["tabular-nums"],
            numberOfLines: 1,
            textOverflow: "ellipsis",
          }}
        >
          {pathText()}
        </Text>
        <If when={ins().savedPath !== ""}>
          <IconButton
            testID="game-directory-copy"
            icon={ICON_COPY}
            label="复制路径"
            tooltip="复制路径"
            variant="outline"
            compact
            onPress={props.onCopy}
          />
        </If>
      </View>
      <View
        testID="game-directory-meta"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <MetaField
          testID="game-directory-version"
          label="客户端版本"
          valueTestID="game-directory-version-value"
          value={ins().clientVersion !== "" ? ins().clientVersion : "—"}
        />
        <View style={{ width: 1, height: 12, backgroundColor: p().border }} />
        <MetaField
          testID="game-directory-space"
          label="可用空间"
          valueTestID="game-directory-space-value"
          value={ins().freeSpaceLabel !== "" ? ins().freeSpaceLabel : "—"}
        />
      </View>
      <View style={{ width: "100%", minWidth: 0, marginTop: -SPACE_3 }}>
        <Collapsible
          open={editing()}
          reveal
          revealSpring={SPRING_DISCLOSURE}
          style={{ width: "100%", minWidth: 0 }}
          content={
            <View style={{ width: "100%", minWidth: 0, gap: SPACE_3, paddingTop: SPACE_3 }}>
              <Hairline />
              <DirectoryRecoveryPanel
                snap={props.snap}
                apply={props.apply}
                manualDir={props.manualDir}
                primaryAction={props.panelPrimaryAction()}
              />
            </View>
          }
        />
      </View>
    </Card>
  );
}

function UpdateCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  primaryAllowed: () => boolean;
  focusKind: () => string;
}) {
  const update = () => props.snap().install.update;
  const primaryAction = () => {
    if (!props.primaryAllowed()) return "";
    return updatePrimaryAction(update(), props.snap().install.primaryAction);
  };
  const primaryKey = () => props.snap().install.primaryAction;
  const showActions = () => update().showCheck || update().showContinue || update().showPause;
  return (
    <Card
      testID="game-update-task-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
        padding: SPACE_4,
      }}
    >
      <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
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
          <CardHeading>增量更新</CardHeading>
          <If when={update().show}>
            <PhaseBadge
              testID="game-update-badge"
              textTestID="game-update-badge-text"
              label={update().phaseLabel}
            />
          </If>
        </View>
        <If when={update().show && props.focusKind() !== "update"}>
          <InlineNoticeRow notice={update().notice} testID="game-update-notice" />
        </If>
        <If when={update().offerFull}>
          <Text style={{ fontSize: BODY, color: p().bodyInk }}>
            增量更新不可用，请使用全量下载重新安装。
          </Text>
        </If>
      </View>
      <If when={showActions()}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
          <Hairline />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <If when={update().showCheck}>
              <WeightedButton
                baseID="game-update-primary"
                label="检查并更新"
                primary={props.primaryAllowed() && primaryKey() === "update" && primaryAction() === "check"}
                onPress={() => props.apply(NativeHomeGame.startUpdate())}
              />
            </If>
            <If when={update().showContinue}>
              <WeightedButton
                baseID="game-update-primary"
                label={update().continueLabel}
                primary={props.primaryAllowed() && primaryKey() === "update" && primaryAction() === "continue"}
                onPress={() => props.apply(NativeHomeGame.startUpdate())}
              />
            </If>
            <If when={update().showPause && !update().needsElevation}>
              <Button
                label="暂停更新"
                variant="secondary"
                onPress={() => props.apply(NativeHomeGame.pauseUpdate())}
              />
            </If>
          </View>
        </View>
      </If>
    </Card>
  );
}

function VerifyCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  primaryAllowed: () => boolean;
  focusKind: () => string;
}) {
  const verify = () => props.snap().install.verify;
  const report = () => verify().report;
  const cancelOpen = signal(false);
  const primaryKey = () => props.snap().install.primaryAction;
  const primaryAction = () =>
    props.primaryAllowed() ? verifyPrimaryAction(verify(), primaryKey()) : "";
  const showActions = () =>
    !verify().needsElevation &&
    (verify().showStart ||
      verify().showScanningControls ||
      verify().showRepair ||
      verify().showResume ||
      verify().showRepairControls);
  return (
    <Card
      testID="game-verify-task-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
        padding: SPACE_4,
      }}
    >
      <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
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
          <CardHeading>校验并修复游戏文件</CardHeading>
          <If when={verify().badgeVisible}>
            <PhaseBadge
              testID="game-verify-badge"
              textTestID="game-verify-badge-text"
              label={verify().phaseLabel}
            />
          </If>
        </View>
        <If when={props.focusKind() !== "verify"}>
          <InlineNoticeRow notice={verify().notice} testID="game-verify-notice" />
        </If>
        <If when={verify().cleanVisible}>
          <Text
            testID="game-verify-clean"
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {verify().cleanText}
          </Text>
        </If>
        <If when={report() != null && report()!.clean === false}>
          <Text
            testID="game-verify-report-summary"
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              color: p().bodyInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {report()?.summary ?? ""}
          </Text>
        </If>
      </View>
      <If when={showActions()}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
          <Hairline />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <If when={verify().showScanningControls}>
              <>
                <Button
                  label="暂停校验"
                  variant="secondary"
                  onPress={() => props.apply(NativeHomeGame.pauseVerify())}
                />
                <Button
                  testID="game-verify-cancel"
                  label="取消校验"
                  variant="secondary"
                  onPress={() => cancelOpen.set(true)}
                />
              </>
            </If>
            <If when={verify().showStart}>
              <WeightedButton
                baseID="game-verify-primary"
                label="开始校验"
                primary={props.primaryAllowed() && primaryAction() === "start"}
                onPress={() => props.apply(NativeHomeGame.startVerify())}
              />
            </If>
            <If when={verify().showRepair}>
              <WeightedButton
                baseID="game-verify-primary"
                label={verify().repairLabel}
                primary={props.primaryAllowed() && primaryAction() === "repair"}
                onPress={() => props.apply(NativeHomeGame.startRepair())}
              />
            </If>
            <If when={verify().showResume}>
              <WeightedButton
                baseID="game-verify-primary"
                label={verify().resumeLabel}
                primary={props.primaryAllowed() && primaryAction() === "resume"}
                onPress={() => props.apply(NativeHomeGame.startRepair())}
              />
            </If>
            <If when={verify().showRepairControls}>
              <>
                <If when={verify().showPauseRepair}>
                  <Button
                    label="暂停修复"
                    variant="secondary"
                    onPress={() => props.apply(NativeHomeGame.pauseRepair())}
                  />
                </If>
                <Button
                  testID="game-repair-cancel"
                  label="取消修复"
                  variant="secondary"
                  onPress={() => cancelOpen.set(true)}
                />
              </>
            </If>
          </View>
        </View>
      </If>
      <ConfirmDialog
        testID="game-verify-cancel-dialog"
        cancelTestID="game-verify-cancel-dialog-cancel"
        confirmTestID="game-verify-cancel-dialog-confirm"
        open={cancelOpen()}
        title="取消校验？"
        description="将停止当前校验扫描，不会修改游戏文件。"
        confirmLabel="取消校验"
        destructive
        onCancel={() => cancelOpen.set(false)}
        onConfirm={() => {
          cancelOpen.set(false);
          props.apply(NativeHomeGame.cancelVerify());
        }}
      />
    </Card>
  );
}

function PreloadCard(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  primaryAllowed: () => boolean;
  focusKind: () => string;
}) {
  const preload = () => props.snap().install.preload;
  const clearing = () => props.snap().install.preloadClearing;
  const clearOpen = signal(false);
  const primaryKey = () => props.snap().install.primaryAction;
  const primaryAction = () =>
    props.primaryAllowed() ? preloadPrimaryAction(preload(), primaryKey()) : "";
  const showActions = () =>
    !preload().needsElevation &&
    (preload().canCheck ||
      preload().canStartDownload ||
      preload().canInstall ||
      preload().canContinue ||
      preload().showPause ||
      preload().canClear);
  return (
    <Card
      testID="game-preload-task-card"
      style={{
        width: "100%",
        minWidth: 0,
        height: "100%",
        gap: SPACE_3,
        alignItems: "stretch",
        justifyContent: "space-between",
        padding: SPACE_4,
      }}
    >
      <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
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
          <CardHeading>预下载更新</CardHeading>
          <If when={preload().badgeVisible}>
            <PhaseBadge
              testID="game-preload-badge"
              textTestID="game-preload-badge-text"
              label={preload().phaseLabel}
            />
          </If>
        </View>
        <If when={preload().versionsLabel !== ""}>
          <Text
            testID="game-preload-versions"
            style={{
              width: "100%",
              minWidth: 0,
              fontSize: BODY,
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {preload().versionsLabel}
          </Text>
        </If>
        <If when={props.focusKind() !== "preload"}>
          <InlineNoticeRow notice={preload().notice} testID="game-preload-notice" />
        </If>
        <If when={clearing()}>
          <Text style={{ fontSize: CONTROL, color: p().ink }}>正在清理预下载…</Text>
        </If>
      </View>
      <If when={showActions()}>
        <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
          <Hairline />
          <View
            style={{
              width: "100%",
              minWidth: 0,
              flexDirection: "row",
              flexWrap: "wrap",
              gap: SPACE_2,
            }}
          >
            <If when={preload().canInstall}>
              <WeightedButton
                baseID="game-preload-primary"
                label="安装更新"
                primary={props.primaryAllowed() && primaryAction() === "install"}
                onPress={() => props.apply(NativeHomeGame.startPreloadInstall())}
              />
            </If>
            <If when={preload().canContinue}>
              <WeightedButton
                baseID="game-preload-primary"
                label={preload().continueLabel}
                primary={props.primaryAllowed() && primaryAction() === "continue"}
                onPress={() => props.apply(NativeHomeGame.startPreloadContinue())}
              />
            </If>
            <If when={preload().canCheck}>
              <WeightedButton
                baseID="game-preload-primary"
                label="检查预下载"
                primary={props.primaryAllowed() && primaryAction() === "check"}
                onPress={() => props.apply(NativeHomeGame.startPreloadCheck())}
              />
            </If>
            <If when={preload().canStartDownload}>
              <WeightedButton
                baseID="game-preload-primary"
                label="开始预下载"
                primary={props.primaryAllowed() && primaryAction() === "start"}
                onPress={() => props.apply(NativeHomeGame.startPreloadDownload())}
              />
            </If>
            <If when={preload().showPause}>
              <Button
                label="暂停预下载"
                variant="secondary"
                onPress={() => props.apply(NativeHomeGame.pausePreload())}
              />
            </If>
            <If when={preload().canClear}>
              <Button
                testID="game-preload-clear"
                label="清理预下载"
                variant="secondary"
                disabled={clearing()}
                onPress={() => clearOpen.set(true)}
              />
            </If>
          </View>
        </View>
      </If>
      <ConfirmDialog
        testID="game-preload-clear-dialog"
        cancelTestID="game-preload-clear-cancel"
        confirmTestID="game-preload-clear-confirm"
        open={clearOpen()}
        title="清理预下载暂存？"
        description="会删除已下载或暂停中的预下载资源，之后需要重新检查并下载；不会删除已安装的游戏文件。"
        confirmLabel="清理预下载"
        destructive
        onCancel={() => clearOpen.set(false)}
        onConfirm={() => {
          clearOpen.set(false);
          props.apply(NativeHomeGame.confirmClearPreload());
        }}
      />
    </Card>
  );
}

function FreshInstallSection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  primaryAllowed: () => boolean;
  focusKind: () => string;
}) {
  const fresh = () => props.snap().install.fresh;
  const primaryKey = () => props.snap().install.primaryAction;
  const primaryAction = () =>
    props.primaryAllowed() ? freshPrimaryAction(fresh(), primaryKey()) : "";
  const noticeMessage = () => {
    if (props.focusKind() === "fresh") return "";
    if (fresh().phaseInterrupted) return fresh().phaseMessageGame;
    if (!fresh().phaseInterrupted && fresh().phaseMessageGame !== "") return fresh().phaseMessageGame;
    return "";
  };
  return (
    <View style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_2 }}>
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
        <CardHeading>下载国服官服</CardHeading>
        <PhaseBadge label={fresh().phaseLabel} testID="game-fresh-badge" />
      </View>
      <Text
        testID="game-fresh-destination"
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: BODY,
          color: p().ink,
          fontVariant: ["tabular-nums"],
        }}
      >
        {fresh().destination === "" ? "尚未选择安装位置" : fresh().destination}
      </Text>
      <If when={fresh().showProgress && fresh().progressRatio > 0}>
        <ProgressBar
          testID="game-fresh-progress"
          value={fresh().progressRatio}
          tone={fresh().phaseInterrupted ? "danger" : "accent"}
          title="下载进度"
        />
      </If>
      <If when={fresh().showProgress && fresh().progressLabel !== ""}>
        <Text
          testID="game-fresh-progress-label"
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: CONTROL,
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {fresh().progressLabel}
        </Text>
      </If>
      <If when={noticeMessage() !== ""}>
        <Text
          testID="game-fresh-phase-message"
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color: fresh().phaseInterrupted ? p().dangerInk : p().bodyInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {noticeMessage()}
        </Text>
      </If>
      <If when={props.focusKind() !== "fresh"}>
        <InlineNoticeRow notice={fresh().notice} testID="game-fresh-notice" />
      </If>
      <View
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          gap: SPACE_2,
        }}
      >
        <If when={fresh().showPause}>
          <Button
            label="暂停下载"
            variant="secondary"
            onPress={() => props.apply(NativeHomeGame.pauseInstall())}
          />
        </If>
        <If when={fresh().showContinue}>
          <Button
            label="继续下载"
            variant="secondary"
            onPress={() => props.apply(NativeHomeGame.startInstall())}
          />
        </If>
        <If when={fresh().canPick}>
          <WeightedButton
            baseID="game-install-pick"
            label="选择安装位置"
            primary={props.primaryAllowed() && primaryAction() === "pick"}
            onPress={() => props.apply(NativeHomeGame.pickInstall())}
          />
        </If>
        <If when={fresh().showStart}>
          <WeightedButton
            baseID="game-install-primary"
            label="开始下载"
            primary={props.primaryAllowed() && primaryAction() === "start"}
            onPress={() => props.apply(NativeHomeGame.startInstall())}
          />
        </If>
      </View>
    </View>
  );
}

function FreshDownloadSection(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  open: Signal<boolean>;
  primaryAllowed: () => boolean;
  focusKind: () => string;
}) {
  const fresh = () => props.snap().install.fresh;
  const active = () => freshActive(fresh());
  const open = () => props.open() || active();
  const summary = () => (fresh().phaseLabel !== "尚未开始" ? fresh().phaseLabel : undefined);
  return (
    <View testID="game-fresh-disclosure" style={{ width: "100%", minWidth: 0 }}>
      <DisclosureSection
        toggleTestID="game-install-fresh-toggle"
        contentTestID="game-install-fresh-content"
        title="全新下载安装"
        summary={summary()}
        open={open()}
        onToggle={() => props.open.set(!props.open())}
      >
        <FreshInstallSection
          snap={props.snap}
          apply={props.apply}
          primaryAllowed={props.primaryAllowed}
          focusKind={props.focusKind}
        />
      </DisclosureSection>
    </View>
  );
}

function FirstUseGuide(props: {
  apply: (action: Promise<HomeGameSnapshot>) => void;
  freshOpen: Signal<boolean>;
}) {
  return (
    <EmptyState
      testID="game-first-use"
      icon={ICON_FOLDER}
      title="尚未定位游戏目录"
      action={
        <>
          <Button
            testID="game-first-use-locate"
            label="定位已有游戏目录"
            variant="primary"
            icon={ICON_FOLDER}
            onPress={() => props.apply(NativeHomeGame.toggleDirectoryEditing())}
          />
          <Button
            testID="game-first-use-download"
            label="全新下载国服官服"
            variant="secondary"
            onPress={() => props.freshOpen.set(true)}
          />
        </>
      }
    />
  );
}

function InvalidFocusBanner(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const ins = () => props.snap().installation;
  return (
    <View
      testID="game-directory-invalid-focus"
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      <View style={{ flex: 1, minWidth: 280 }}>
        <AlertBanner
          testID="game-directory-invalid-banner"
          tone="danger"
          message={ins().savedError?.message ?? "默认目录已失效，请重新选择游戏目录。"}
        />
      </View>
      <Button
        testID="game-directory-relocate"
        label="重新定位目录"
        variant="primary"
        onPress={() => props.apply(NativeHomeGame.toggleDirectoryEditing())}
      />
    </View>
  );
}

function ElevationFocusBanner(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
}) {
  const install = () => props.snap().install;
  const kind = () => needsElevationKind(install());
  const notice = () => {
    switch (kind()) {
      case "verify":
        return install().verify.notice;
      case "update":
        return install().update.notice;
      case "preload":
        return install().preload.notice;
      default:
        return null;
    }
  };
  const fallback = () => {
    switch (kind()) {
      case "verify":
        return "当前目录需要管理员权限才能修复问题文件；取消不会修改游戏文件。";
      case "update":
        return "当前目录需要管理员权限才能更新；取消不会修改游戏文件。";
      case "preload":
        return "当前目录需要管理员权限才能预下载；取消不会修改游戏文件。";
      default:
        return "";
    }
  };
  const message = () => notice()?.message ?? fallback();
  const tone = () => (notice()?.tone === "danger" ? ("danger" as const) : ("warning" as const));
  const typeKey = () => {
    switch (kind()) {
      case "verify":
        return "repair";
      case "update":
        return "update";
      case "preload":
        return "preload";
      default:
        return "";
    }
  };
  return (
    <If when={kind() != null}>
      <View
        testID="game-elevation-focus"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <View style={{ flex: 1, minWidth: 280 }}>
          <AlertBanner
            testID="game-elevation-banner"
            tone={tone()}
            message={message()}
          />
        </View>
        <Button
          testID="game-elevation-restart"
          label="以管理员身份重启启动器"
          variant="primary"
          onPress={() => props.apply(NativeHomeGame.restartElevated())}
        />
        <Button
          testID="game-elevation-cancel"
          label="取消"
          variant="secondary"
          onPress={() => props.apply(NativeHomeGame.cancelPendingElevation(typeKey()))}
        />
      </View>
    </If>
  );
}

function VerifyIssuesTable(props: {
  report: () => VerifyReportSnapshot;
}) {
  const filter = signal<IssueFilter>("all");
  const report = () => props.report();
  const filtered = () =>
    report().issues.filter((issue) => filter() === "all" || issue.kind === filter());
  const columns: readonly DataTableColumn<VerifyIssueSnapshot>[] = [
    {
      key: "kind",
      label: "问题类型",
      flex: 1,
      minWidth: 104,
      value: (row) => row.kindLabel,
    },
    {
      key: "path",
      label: "文件路径",
      flex: 3,
      minWidth: 200,
      value: (row) => row.path,
    },
  ];
  return (
    <Card
      testID="game-verify-issues-content"
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        alignItems: "stretch",
        padding: SPACE_4,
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
        <CardHeading>校验问题</CardHeading>
        <PillBadge
          testID="game-verify-issues-count"
          label={`${report().count} 个问题文件`}
          tone="neutral"
        />
      </View>
      <View
        testID="game-verify-issue-filters"
        style={{
          width: "100%",
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_2,
        }}
      >
        <FilterChip
          testID="game-verify-issue-filter-all"
          label="全部"
          selected={filter() === "all"}
          onPress={() => filter.set("all")}
        />
        <FilterChip
          testID="game-verify-issue-filter-missing"
          label="缺失"
          selected={filter() === "missing"}
          onPress={() => filter.set("missing")}
        />
        <FilterChip
          testID="game-verify-issue-filter-size"
          label="大小不符"
          selected={filter() === "size_mismatch"}
          onPress={() => filter.set("size_mismatch")}
        />
        <FilterChip
          testID="game-verify-issue-filter-hash"
          label="内容不一致"
          selected={filter() === "hash_mismatch"}
          onPress={() => filter.set("hash_mismatch")}
        />
        <Text
          testID="game-verify-issue-filter-counts"
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`缺失 ${report().missingCount} · 大小不符 ${report().sizeMismatchCount} · 内容不一致 ${report().hashMismatchCount}`}
        </Text>
      </View>
      <If
        when={filtered().length > 0}
        else={
          <Text
            testID="game-verify-issue-filter-empty"
            style={{ fontSize: BODY, color: p().mutedInk }}
          >
            当前筛选下没有问题文件
          </Text>
        }
      >
        <DataTable
          testID="game-verify-issues-table"
          label="校验问题"
          columns={columns}
          rows={filtered()}
          rowKey={(row) => `${row.kind}:${row.path}`}
        />
      </If>
      <If when={report().remainder > 0}>
        <Text
          testID="game-verify-issues-remainder"
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {`另有 ${report().remainder} 个问题文件未显示`}
        </Text>
      </If>
    </Card>
  );
}

function PlaytimeSection(props: {
  snap: () => HomeGameSnapshot;
  contentWidth: () => number;
  clearOpen: Signal<boolean>;
}) {
  const play = () => props.snap().playtime;
  const sessionFilter = signal<SessionFilter>("all");
  const metricsColumns = () => {
    const width = props.contentWidth();
    if (width >= OVERVIEW_SIX_COLUMN_WIDTH) return 6;
    if (width >= OVERVIEW_TWO_COLUMN_WIDTH) return 3;
    return 2;
  };
  const analysisSplit = () => props.contentWidth() >= OVERVIEW_TWO_COLUMN_WIDTH;
  const averageLabel = () => {
    const count = play().sessionCount;
    if (count <= 0) return "—";
    return formatSeconds(Math.floor(play().totalSeconds / count));
  };
  const sessions = () => {
    const filter = sessionFilter();
    if (filter === "week") return play().sessions.filter((row) => row.recent);
    if (filter === "cross") return play().sessions.filter((row) => row.crossDay);
    return play().sessions;
  };
  const sessionColumns: readonly DataTableColumn<PlaytimeSessionSnapshot>[] = [
    {
      key: "start",
      label: "开始时间",
      flex: 1,
      minWidth: 120,
      value: (row) => row.startLabel,
    },
    {
      key: "end",
      label: "结束时间",
      flex: 1,
      minWidth: 120,
      value: (row) => row.endLabel,
    },
    {
      key: "duration",
      label: "持续时长",
      flex: 1,
      minWidth: 128,
      numeric: true,
      value: (row) => row.durationLabel,
      render: (row) => (
        <View
          style={{
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "flex-end",
            gap: SPACE_1,
            minWidth: 0,
          }}
        >
          <Text
            style={{
              fontSize: BODY,
              color: row.running ? p().accent : p().ink,
              fontWeight: row.running ? "600" : "400",
              fontVariant: ["tabular-nums"],
            }}
          >
            {row.durationLabel}
          </Text>
          <If when={row.crossDay}>
            <PillBadge
              testID={`playtime-session-${row.key}-cross-day`}
              label="跨日"
              tone="neutral"
            />
          </If>
        </View>
      ),
    },
  ];
  const metrics = () => [
    {
      testID: "playtime-metric-total",
      label: "累计总时长",
      value: play().totalLabel,
    },
    {
      testID: "playtime-metric-today",
      label: "今日时长",
      value: play().todayLabel,
    },
    {
      testID: "playtime-metric-week",
      label: "近 7 天时长",
      value: play().weekLabel,
    },
    {
      testID: "playtime-metric-month",
      label: "本月时长",
      value: play().monthLabel,
    },
    {
      testID: "playtime-metric-count",
      label: "累计游玩次数",
      value: play().countLabel,
    },
    {
      testID: "playtime-metric-average",
      label: "单次均值",
      value: averageLabel(),
    },
  ];
  return (
    <Card
      testID="playtime-section"
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_3,
        alignItems: "stretch",
        padding: SPACE_4,
      }}
    >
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
        <View style={{ flexDirection: "row", alignItems: "center", gap: SPACE_2 }}>
          <CardHeading testID="playtime-title">游玩时间</CardHeading>
          <PillBadge
            testID="playtime-badge"
            textTestID="playtime-badge-text"
            label={play().badgeLabel}
            tone={play().running ? "accent" : "neutral"}
          />
        </View>
      </View>
      <If when={play().error != null}>
        <Text
          testID="playtime-error"
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color:
              play().error?.tone === "danger"
                ? p().dangerInk
                : play().error?.tone === "warning"
                  ? p().warningInk
                  : p().bodyInk,
          }}
        >
          {play().error?.message ?? ""}
        </Text>
      </If>
      <If
        when={!play().empty}
        else={
          <EmptyState
            testID="playtime-empty"
            title="暂无游玩记录"
            message="启动游戏后自动记录。"
          />
        }
      >
        <View
          testID="playtime-content"
          style={{ width: "100%", minWidth: 0, alignItems: "stretch", gap: SPACE_3 }}
        >
        <View
          testID="playtime-metrics"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: `repeat(${metricsColumns()}, minmax(0, 1fr))`,
            gap: SPACE_2,
          }}
        >
          <Each of={metrics()} key={(metric) => metric.testID}>
            {(metric) => (
              <SubtleCell
                testID={metric().testID}
                label={metric().label}
                labelTestID={`${metric().testID}-label`}
                value={metric().value}
                valueTestID={`${metric().testID}-value`}
                style={{ width: "100%", minWidth: 0 }}
              />
            )}
          </Each>
        </View>
        <View
          testID="playtime-analysis"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: analysisSplit()
              ? "minmax(0, 5fr) minmax(0, 7fr)"
              : "minmax(0, 1fr)",
            gap: SPACE_4,
            alignItems: "start",
          }}
        >
          <SubtleCell
            testID="playtime-days"
            style={{
              width: "100%",
              minWidth: 0,
              alignSelf: "start",
              alignItems: "stretch",
              padding: SPACE_4,
              gap: SPACE_3,
            }}
          >
            <Text style={{ fontSize: CONTROL, fontWeight: "500", color: p().ink }}>
              近 7 天每日时长
            </Text>
            <View
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                alignItems: "stretch",
                gap: SPACE_2,
                height: 168,
              }}
            >
              <Each of={play().days} key="index">
                {(day, index) => (
                  <View
                    testID={`playtime-day-${index()}`}
                    style={{
                      flex: 1,
                      minWidth: 0,
                      height: "100%",
                      flexDirection: "column",
                      alignItems: "stretch",
                      justifyContent: "flex-end",
                      gap: SPACE_1,
                    }}
                  >
                    <Text
                      testID={`playtime-day-${index()}-duration`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        fontSize: META,
                        color: day().today ? p().accent : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        textAlign: "center",
                        numberOfLines: 1,
                      }}
                    >
                      {day().duration}
                    </Text>
                    <View
                      testID={`playtime-day-${index()}-track`}
                      style={{
                        width: "100%",
                        height: 120,
                        borderRadius: 2,
                        backgroundColor: p().progressTrack,
                        justifyContent: "flex-end",
                        overflow: "hidden",
                      }}
                    >
                      <View
                        testID={`playtime-day-${index()}-bar`}
                        style={{
                          width: "100%",
                          height: day().hasTime
                            ? Math.max(4, Math.round(day().fraction * 120))
                            : 0,
                          borderRadius: 2,
                          backgroundColor: day().today ? p().accent : p().mutedInk,
                        }}
                      />
                    </View>
                    <Text
                      testID={`playtime-day-${index()}-label`}
                      style={{
                        width: "100%",
                        minWidth: 0,
                        fontSize: META,
                        color: day().today ? p().accent : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        textAlign: "center",
                        numberOfLines: 1,
                        textOverflow: "ellipsis",
                      }}
                    >
                      {day().label}
                    </Text>
                  </View>
                )}
              </Each>
            </View>
          </SubtleCell>
          <View
            testID="playtime-sessions"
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
                style={{
                  flex: 1,
                  minWidth: 120,
                  fontSize: CONTROL,
                  fontWeight: "500",
                  color: p().ink,
                }}
              >
                会话明细
              </Text>
              <Button
                testID="playtime-clear"
                label="清空记录"
                variant="ghost"
                disabled={play().empty}
                onPress={() => {
                  if (!play().empty) props.clearOpen.set(true);
                }}
                style={{
                  minHeight: 28,
                  paddingHorizontal: SPACE_2,
                  paddingVertical: SPACE_1,
                }}
              />
            </View>
            <View
              testID="playtime-session-filters"
              style={{
                width: "100%",
                minWidth: 0,
                flexDirection: "row",
                flexWrap: "wrap",
                alignItems: "center",
                gap: SPACE_2,
              }}
            >
              <FilterChip
                testID="playtime-session-filter-all"
                label="全部"
                selected={sessionFilter() === "all"}
                onPress={() => sessionFilter.set("all")}
              />
              <FilterChip
                testID="playtime-session-filter-week"
                label="近 7 天"
                selected={sessionFilter() === "week"}
                onPress={() => sessionFilter.set("week")}
              />
              <FilterChip
                testID="playtime-session-filter-cross"
                label="跨日会话"
                selected={sessionFilter() === "cross"}
                onPress={() => sessionFilter.set("cross")}
              />
            </View>
            <Scroll
              testID="playtime-sessions-scroll"
              horizontal
              style={{ width: "100%", minWidth: 0 }}
            >
              <View style={{ width: "100%", minWidth: 420 }}>
                <If
                  when={sessions().length > 0}
                  else={
                    <Text
                      testID="playtime-sessions-empty"
                      style={{ fontSize: BODY, color: p().mutedInk }}
                    >
                      没有符合条件的会话
                    </Text>
                  }
                >
                  <DataTable
                    testID="playtime-sessions-table"
                    label="近期游玩会话"
                    columns={sessionColumns}
                    rows={sessions()}
                    rowKey={(row) => row.key}
                  />
                </If>
              </View>
            </Scroll>
          </View>
        </View>
        </View>
      </If>
    </Card>
  );
}

function GameBody(props: {
  snap: () => HomeGameSnapshot;
  apply: (action: Promise<HomeGameSnapshot>) => void;
  contentWidth: () => number;
  manualDir: Signal<string>;
  freshOpen: Signal<boolean>;
  clearPlaytimeOpen: Signal<boolean>;
  onCopy: () => void;
}) {
  const snap = () => props.snap();
  const ins = () => snap().installation;
  const install = () => snap().install;
  const play = () => snap().playtime;
  const invalid = () => savedInvalid(ins());
  const editing = () => ins().editing;
  const elevationKind = () => (ins().ready && !editing() ? needsElevationKind(install()) : null);
  const freshEngaged = () => {
    const fresh = install().fresh;
    return (
      fresh.destination !== "" ||
      fresh.showProgress ||
      fresh.showContinue ||
      fresh.showPause ||
      fresh.phaseInterrupted
    );
  };
  const firstUse = () =>
    !ins().ready &&
    ins().savedState === "none" &&
    ins().savedError == null &&
    play().empty &&
    !props.freshOpen() &&
    !freshEngaged();
  const panelPrimaryAction = () => {
    if (!editing()) return "";
    const candidates = ins().candidates.length;
    return candidates > 0 ? "confirm" : "manual";
  };
  const primaryAllowed = () => {
    if (!install().available) return false;
    if (invalid()) return false;
    if (editing()) return false;
    if (elevationKind() != null) return false;
    if (firstUse()) return false;
    if (install().primaryAction === "pickInstall" || install().primaryAction === "install") {
      return ins().ready || !firstUse();
    }
    if (!ins().ready) {
      return ins().savedState === "none" && ins().savedError == null && !firstUse();
    }
    return true;
  };
  const taskPrimaryAllowed = () => {
    if (!ins().ready) return false;
    if (invalid()) return false;
    if (editing()) return false;
    if (elevationKind() != null) return false;
    return true;
  };
  const focusKind = () => {
    const model = focusTaskFor(snap());
    return model?.kind ?? "";
  };
  const showFocus = () => {
    const model = focusTaskFor(snap());
    if (model === null) return false;
    if (ins().ready) return true;
    return !invalid() && ins().savedState === "none" && model.kind === "fresh";
  };
  const showMaintenance = () => install().available && ins().ready;
  const showIssues = () => {
    const report = install().verify.report;
    return report != null && !report.clean && !firstUse();
  };
  const showFresh = () => install().available && !firstUse();
  const showPlaytime = () => play().supported && (!play().empty || ins().ready);
  const columns = () => {
    const width = props.contentWidth();
    return width >= OVERVIEW_TWO_COLUMN_WIDTH ? "repeat(3, minmax(0, 1fr))" : "minmax(0, 1fr)";
  };
  return (
    <View testID="launcher-game" style={{ width: "100%", minWidth: 0, gap: SPACE_4 }}>
      <OverviewCard
        snap={props.snap}
        apply={props.apply}
        manualDir={props.manualDir}
        firstUse={firstUse}
        onCopy={props.onCopy}
        panelPrimaryAction={panelPrimaryAction}
      />
      <If when={invalid() && !editing()}>
        <InvalidFocusBanner snap={props.snap} apply={props.apply} />
      </If>
      <If when={elevationKind() != null}>
        <ElevationFocusBanner snap={props.snap} apply={props.apply} />
      </If>
      <If when={firstUse()}>
        <FirstUseGuide apply={props.apply} freshOpen={props.freshOpen} />
      </If>
      <If when={showFocus()}>
        <FocusTaskStrip snap={props.snap} />
      </If>
      <If when={showMaintenance()}>
        <View
          testID="game-maintenance"
          style={{
            width: "100%",
            minWidth: 0,
            display: "grid",
            gridTemplateColumns: columns(),
            gap: SPACE_3,
            alignItems: "stretch",
          }}
        >
          <UpdateCard
            snap={props.snap}
            apply={props.apply}
            primaryAllowed={taskPrimaryAllowed}
            focusKind={focusKind}
          />
          <VerifyCard
            snap={props.snap}
            apply={props.apply}
            primaryAllowed={taskPrimaryAllowed}
            focusKind={focusKind}
          />
          <PreloadCard
            snap={props.snap}
            apply={props.apply}
            primaryAllowed={taskPrimaryAllowed}
            focusKind={focusKind}
          />
        </View>
      </If>
      <If when={showIssues()}>
        <VerifyIssuesTable report={() => install().verify.report!} />
      </If>
      <If when={showFresh()}>
        <FreshDownloadSection
          snap={props.snap}
          apply={props.apply}
          open={props.freshOpen}
          primaryAllowed={primaryAllowed}
          focusKind={focusKind}
        />
      </If>
      <If when={showPlaytime()}>
        <PlaytimeSection
          snap={props.snap}
          contentWidth={props.contentWidth}
          clearOpen={props.clearPlaytimeOpen}
        />
      </If>
    </View>
  );
}

/** TSX Game Management page. */
export function GamePage(props: GamePageProps) {
  const controller = createHomeGameController(props.active);
  const freshOpen = signal(false);
  const clearPlaytimeOpen = signal(false);
  const manualDir = signal("");
  let receiptSeen = false;
  let lastReceiptSeq = 0;
  let previousSnapshot: HomeGameSnapshot | null = null;

  effect(() => {
    const snap = controller.snapshot();
    const ins = snap.installation;
    if (!receiptSeen) {
      receiptSeen = true;
      lastReceiptSeq = ins.receiptSeq;
    } else if (ins.receiptSeq !== lastReceiptSeq) {
      lastReceiptSeq = ins.receiptSeq;
      if (ins.receipt) {
        pushNotification({
          tone: receiptTone(ins.receipt.tone),
          title: "游戏目录",
          message: ins.receipt.message,
          source: "game",
          testID: "game-directory-receipt",
        });
      }
    }
    if (previousSnapshot !== null) {
      const previous = previousSnapshot;
      const beforePreloadClear = previous.install.preload.notice?.message ?? "";
      const afterPreloadClear = snap.install.preload.notice?.message ?? "";
      if (
        beforePreloadClear !== afterPreloadClear &&
        afterPreloadClear === "预下载暂存已清理"
      ) {
        pushNotification({
          tone: "accent",
          title: "清理预下载",
          message: afterPreloadClear,
          source: "game",
          testID: "game-receipt-preload-clear",
        });
      }
      const beforeCancel =
        previous.install.verify.notice?.message ?? "";
      const afterCancel = snap.install.verify.notice?.message ?? "";
      if (
        beforeCancel !== afterCancel &&
        (afterCancel.includes("校验已取消") || afterCancel.includes("修复已取消"))
      ) {
        pushNotification({
          tone:
            snap.install.verify.notice?.tone === "danger"
              ? "danger"
              : "neutral",
          title: afterCancel.includes("校验已取消") ? "校验已取消" : "修复已取消",
          message: afterCancel,
          source: "game",
          testID: "game-receipt-task-cancel",
        });
      }
    }
    previousSnapshot = snap;
  });

  const copyPath = () => {
    const path = controller.snapshot().installation.savedPath;
    if (path === "") return;
    Clipboard.writeText(path)
      .then((result) => {
        if (result === "failed") {
          pushNotification({
            tone: "danger",
            title: "复制路径",
            message: "复制失败，请手动选择路径。",
            source: "game",
            testID: "game-receipt-copy",
          });
        } else {
          pushNotification({
            tone: "accent",
            title: "复制路径",
            message: "已复制游戏目录路径。",
            source: "game",
            testID: "game-receipt-copy",
          });
        }
      })
      .catch(() => {
        pushNotification({
          tone: "danger",
          title: "复制路径",
          message: "复制失败，请手动选择路径。",
          source: "game",
          testID: "game-receipt-copy",
        });
      });
  };

  const contentWidth = () =>
    Math.min(
      windowSize().width -
        (props.collapsed ? SIDEBAR_COLLAPSED_WIDTH : SIDEBAR_EXPANDED_WIDTH) -
        1,
      CONTENT_MAX_WIDTH,
    );
  const narrow = () => contentWidth() < NARROW_CONTENT_WIDTH;
  const applyWithReceipt = (
    action: Promise<HomeGameSnapshot>,
    title: string,
    message: string,
    testID: string,
  ) => {
    action
      .then(() => {
        pushNotification({
          tone: "accent",
          title,
          message,
          source: "game",
          testID,
        });
      })
      .catch(() => {});
    controller.apply(action);
  };
  const clearPlaytime = () => {
    clearPlaytimeOpen.set(false);
    applyWithReceipt(
      NativeHomeGame.clearPlaytime(),
      "游玩记录",
      "已清空全部游玩记录。",
      "game-receipt-playtime-clear",
    );
  };
  return (
    <Scroll
      testID="launcher-game-scroll"
      style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}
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
        <PageHeader title="游戏管理" />
        <GameBody
          snap={() => controller.snapshot()}
          apply={controller.apply}
          contentWidth={contentWidth}
          manualDir={manualDir}
          freshOpen={freshOpen}
          clearPlaytimeOpen={clearPlaytimeOpen}
          onCopy={copyPath}
        />
        <ConfirmDialog
          testID="playtime-clear-dialog"
          cancelTestID="playtime-clear-cancel"
          confirmTestID="playtime-clear-confirm"
          open={clearPlaytimeOpen()}
          title="确认清空全部游玩记录？"
          description="将永久删除本机保存的所有游玩时长、每日统计与会话明细；若当前正在游戏中，本次计时将从当前时刻重新累计。此操作不影响各游戏 UID 的数据或米游社授权。"
          confirmLabel="清空"
          destructive
          onCancel={() => clearPlaytimeOpen.set(false)}
          onConfirm={clearPlaytime}
        />
      </View>
    </Scroll>
  );
}
