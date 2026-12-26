//! Isolated probe entry for the wave-1 shared primitives contract tests.
import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import {
  Button,
  Checkbox,
  ConfirmDialog,
  ContentDialog,
  IconButton,
  PillBadge,
  ProgressBar,
  SegmentedControl,
  StatusChip,
  StepIndicator,
  ToggleSwitch,
} from "../../ui/design/components";
import { ICON_DISMISS, ICON_INFO } from "../../ui/design/icons";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function PrimitivesWave1Probe() {
  const checkboxChecked = signal(true);
  const loading = signal(false);
  const segment = signal("a");
  const toggle = signal(true);
  const contentOpen = signal(false);
  const confirmOpen = signal(false);
  return (
    <View
      testID="wave1-probe"
      style={{
        flex: 1,
        padding: SPACE_4,
        gap: SPACE_2,
        backgroundColor: p().paper,
        alignItems: "flex-start",
      }}
    >
      <StepIndicator
        testID="step-stops"
        label="扫码步骤"
        current={1}
        steps={[
          { label: "生成二维码" },
          { label: "手机确认授权" },
          { label: "校验游戏 UID" },
        ]}
      />
      <StepIndicator
        testID="step-numbered"
        variant="numbered"
        label="编号步骤"
        current={2}
        steps={[
          { label: "生成二维码" },
          { label: "手机确认授权" },
          { label: "校验游戏 UID" },
        ]}
      />
      <Button testID="btn-primary" variant="primary" label="主按钮" icon={ICON_INFO} />
      <Button testID="btn-secondary" variant="secondary" label="柔和次按钮" />
      <Button testID="btn-outline" variant="outline" label="描边按钮" />
      <Button testID="btn-ghost" variant="ghost" label="幽灵按钮" />
      <Button testID="btn-danger" variant="danger" label="危险按钮" />
      <Button testID="btn-danger-quiet" variant="dangerQuiet" label="清空" />
      <Button
        testID="btn-loading"
        variant="outline"
        label={loading() ? "同步中…" : "同步祈愿记录"}
        loading={loading()}
        onPress={() => loading.set(true)}
      />
      <IconButton
        testID="icon-outline"
        icon={ICON_INFO}
        label="刷新数据"
        variant="outline"
      />
      <IconButton
        testID="icon-compact"
        icon={ICON_DISMISS}
        label="关闭"
        compact
      />
      <ToggleSwitch
        testID="switch-regular"
        label="常规开关"
        checked={toggle()}
        onChange={(checked) => toggle.set(checked)}
      />
      <ToggleSwitch
        compact
        testID="switch-compact"
        label="紧凑开关"
        checked={false}
        onChange={() => {}}
      />
      <Checkbox
        testID="checkbox-checked"
        label="已完成"
        checked={checkboxChecked()}
        onChange={(checked) => checkboxChecked.set(checked)}
      />
      <View testID="checkbox-value">
        <Text>{String(checkboxChecked())}</Text>
      </View>
      <Checkbox
        testID="checkbox-mixed"
        accessibilityLabel="部分选中"
        checked="mixed"
        onChange={() => {}}
      />
      <Checkbox
        testID="checkbox-error"
        accessibilityLabel="错误项"
        checked={false}
        error
        onChange={() => {}}
      />
      <Checkbox
        testID="checkbox-disabled"
        accessibilityLabel="禁用项"
        checked={false}
        disabled
        onChange={() => {}}
      />
      <SegmentedControl
        testID="segment"
        label="主题模式"
        value={segment()}
        options={[
          { value: "a", label: "跟随系统" },
          { value: "b", label: "浅色" },
          { value: "c", label: "深色" },
        ]}
        onChange={(value) => segment.set(value)}
      />
      <View testID="segment-value">
        <Text>{segment()}</Text>
      </View>
      <PillBadge testID="badge-positive" label="已完成" tone="positive" />
      <PillBadge testID="badge-pending" label="未检查" tone="pending" />
      <StatusChip testID="chip-done" label="已授权" status="done" />
      <StatusChip testID="chip-pending" label="待核验" status="pending" />
      <StatusChip testID="chip-warning" label="即将过期" status="warning" />
      <StatusChip testID="chip-danger" label="校验失败" status="danger" />
      <ProgressBar testID="progress-regular" title="游戏资源校验" value={0.68} />
      <ProgressBar
        testID="progress-thin"
        title="角色活动祈愿已垫"
        value={0.84}
        tone="warning"
        thin
      />
      <ProgressBar
        testID="progress-custom"
        title="祈愿记录"
        value={0.76}
        tone="danger"
        valueLabel="76 / 90 抽"
      />
      <ProgressBar
        testID="progress-segments"
        title="成就合辑进度"
        value={8 / 12}
        segments={12}
      />
      <ProgressBar testID="progress-bare" label="裸进度" value={0.5} motionMs={0} />
      <Button
        testID="open-content"
        label="打开内容弹窗"
        variant="outline"
        onPress={() => contentOpen.set(true)}
      />
      <ContentDialog
        open={contentOpen()}
        title="导入背包快照文件"
        testID="content-dialog"
        closeTestID="content-close"
        onClose={() => contentOpen.set(false)}
      >
        <Text>内容</Text>
      </ContentDialog>
      <Button
        testID="open-confirm"
        label="打开确认弹窗"
        variant="danger"
        onPress={() => confirmOpen.set(true)}
      />
      <ConfirmDialog
        testID="confirm-wave"
        open={confirmOpen()}
        title="移除 UID 100012345 的数据空间？"
        description="将永久删除该 UID 在本机保存的数据，且无法恢复。其他 UID 会保留。"
        confirmLabel="移除"
        destructive
        onCancel={() => confirmOpen.set(false)}
        onConfirm={() => confirmOpen.set(false)}
      />
    </View>
  );
}

mount(() => (
  <Window id="main">
    <PrimitivesWave1Probe />
  </Window>
));
