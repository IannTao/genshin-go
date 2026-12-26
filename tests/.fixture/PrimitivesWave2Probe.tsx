//! Isolated probe entry for the wave-2 shared primitives contract tests.
import { Scroll, Text, View, mount, signal } from "nsh";
import type { ViewRef } from "nsh";
import { Window } from "nsh/desktop";
import {
  AlertBanner,
  Button,
  Card,
  DataTable,
  DisclosureSection,
  PageTabs,
  PillBadge,
  Popover,
  SelectControl,
  SubtleCell,
  TextInput,
  ToastStack,
  clearToasts,
  pushToast,
  type DataTableColumn,
} from "../../ui/design/components";
import { ICON_COMPASS } from "../../ui/design/icons";
import { SPACE_2, SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

interface ProbeRow {
  id: number;
  name: string;
  status: string;
  pity: number;
  time: string;
}

const ROWS: readonly ProbeRow[] = [
  { id: 1, name: "芙宁娜", status: "up", pity: 74, time: "2026-12-18 20:14" },
  { id: 2, name: "那维莱特", status: "up", pity: 31, time: "2026-11-29 19:02" },
  { id: 3, name: "刻晴", status: "off", pity: 78, time: "2026-11-04 14:46" },
];

function PrimitivesWave2Probe() {
  const uid = signal("100012345");
  const pool = signal("character");
  const fps = signal("60");
  const popoverOpen = signal(false);
  const popoverAnchor = signal<ViewRef | null>(null);
  const popoverCount = signal(0);
  const alertCount = signal(0);
  const tab = signal("roster");
  const disclosureOpen = signal(false);
  const selectedRow = signal(1);
  const sort = signal<{ key: string; direction: "asc" | "desc" }>({
    key: "pity",
    direction: "desc",
  });
  const subtleCount = signal(0);
  const sortedRows = () => {
    const active = sort();
    const rows = [...ROWS].sort((a, b) =>
      active.direction === "asc" ? a.pity - b.pity : b.pity - a.pity,
    );
    return rows;
  };
  const columns: readonly DataTableColumn<ProbeRow>[] = [
    {
      key: "name",
      label: "名称",
      flex: 1.4,
      value: (row) => row.name,
    },
    {
      key: "status",
      label: "状态",
      flex: 1,
      render: (row) =>
        row.status === "up" ? (
          <PillBadge label="限定 UP" tone="positive" />
        ) : (
          <PillBadge label="常驻歪出" tone="warning" />
        ),
    },
    {
      key: "pity",
      label: "当次水位",
      numeric: true,
      sortable: true,
      value: (row) => `${row.pity} 抽`,
    },
    {
      key: "time",
      label: "获取时间",
      numeric: true,
      flex: 1.6,
      value: (row) => row.time,
    },
  ];
  return (
    <Scroll style={{ flex: 1, minHeight: 0, minWidth: 0, backgroundColor: p().paper }}>
      <View
        testID="wave2-probe"
        style={{
          padding: SPACE_4,
          gap: SPACE_4,
          alignItems: "flex-start",
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "flex-end", gap: SPACE_2 }}>
          <View style={{ gap: SPACE_2 }}>
            <Text style={{ fontSize: 12, color: p().mutedInk }}>游戏 UID</Text>
            <TextInput
              testID="uid-input"
              accessibilityLabel="游戏 UID"
              placeholder="9–10 位数字 UID"
              value={uid()}
              onChange={({ value }) => uid.set(value)}
              onClear={() => uid.set("")}
              icon={ICON_COMPASS}
              style={{ width: 260 }}
            />
          </View>
          <TextInput
            testID="invalid-input"
            accessibilityLabel="路径"
            value=""
            invalid
            onChange={() => {}}
            style={{ width: 220 }}
          />
          <TextInput
            testID="dense-input"
            accessibilityLabel="紧凑输入"
            value="120"
            dense
            onChange={() => {}}
            style={{ width: 96 }}
          />
        </View>
        <View testID="uid-value">
          <Text>{uid()}</Text>
        </View>

        <View style={{ flexDirection: "row", alignItems: "flex-end", gap: SPACE_2 }}>
          <SelectControl
            label="祈愿卡池"
            testID="pool-select"
            menuTestID="pool-menu"
            value={pool()}
            options={[
              { value: "character", label: "角色活动祈愿", group: "限定卡池" },
              { value: "weapon", label: "武器活动祈愿", group: "限定卡池" },
              { value: "standard", label: "常驻祈愿", group: "常规与集录" },
              { value: "chronicled", label: "集录祈愿", group: "常规与集录" },
            ]}
            onChange={(value) => pool.set(value)}
            style={{ width: 220 }}
          />
          <SelectControl
            label="帧率"
            dense
            testID="fps-select"
            menuTestID="fps-menu"
            value={fps()}
            options={[
              { value: "60", label: "60 FPS" },
              { value: "120", label: "120 FPS" },
              { value: "144", label: "144 FPS" },
            ]}
            onChange={(value) => fps.set(value)}
            style={{ width: 140 }}
            menuWidth={160}
          />
          <View testID="pool-value">
            <Text>{pool()}</Text>
          </View>
        </View>

        <View style={{ flexDirection: "row", alignItems: "flex-start", gap: SPACE_2 }}>
          <Button
            testID="popover-anchor"
            label="通知中心"
            variant="outline"
            expanded={popoverOpen()}
            controlRef={(node) => {
              popoverAnchor.set(node);
            }}
            onPress={() => popoverOpen.set(!popoverOpen())}
          />
          <Button
            testID="popover-outside"
            label="外部按钮"
            variant="ghost"
            onPress={() => {}}
          />
          <Popover
            open={popoverOpen()}
            onOpenChange={(next) => popoverOpen.set(next)}
            anchor={popoverAnchor()}
            label="通知中心"
            testID="popover-panel"
            width={260}
          >
            <Text style={{ fontSize: 13, fontWeight: "600", color: p().ink }}>
              社区签到已完成
            </Text>
            <Button
              testID="popover-action"
              label={`计数 ${popoverCount()}`}
              variant="ghost"
              onPress={() => popoverCount.update((value) => value + 1)}
            />
          </Popover>
        </View>

        <View style={{ flexDirection: "row", alignItems: "flex-start", gap: SPACE_2 }}>
          <Button
            testID="toast-positive-btn"
            label="成功 Toast"
            variant="outline"
            onPress={() => {
              pushToast({
                tone: "accent",
                title: "预设穿戴完成",
                message: "芙宁娜 · 5 件圣遗物全部匹配",
                timeoutMs: null,
                testID: "toast-positive",
              });
            }}
          />
          <Button
            testID="toast-warning-btn"
            label="警告 Toast"
            variant="outline"
            onPress={() => {
              pushToast({
                tone: "warning",
                title: "授权即将过期",
                message: "米哈游账号 28491032 请重新扫码续期",
                timeoutMs: null,
                testID: "toast-warning",
              });
            }}
          />
          <Button
            testID="toast-danger-btn"
            label="错误 Toast"
            variant="outline"
            onPress={() => {
              pushToast({
                tone: "danger",
                title: "游戏目录校验失败",
                message: "缺少核心资源文件，请重试校验",
                timeoutMs: null,
                testID: "toast-danger",
              });
            }}
          />
          <Button
            testID="toast-extra-btn"
            label="第四条 Toast"
            variant="outline"
            onPress={() => {
              pushToast({
                tone: "accent",
                title: "背包快照已导入",
                message: "UID 100012345 · 共写入 318 件圣遗物",
                timeoutMs: null,
                testID: "toast-extra",
              });
            }}
          />
          <Button
            testID="toast-clear-btn"
            label="清空提示"
            variant="ghost"
            onPress={clearToasts}
          />
          <ToastStack testID="wave2-toasts" />
        </View>

        <View style={{ width: "100%", gap: SPACE_2 }}>
          <AlertBanner
            testID="alert-positive"
            tone="accent"
            title="祈愿同步完成"
            message="新增 142 条记录 · UID 100012345"
            actionLabel="查看明细"
            actionTestID="alert-positive-action"
            onAction={() => alertCount.update((value) => value + 1)}
          />
          <AlertBanner
            testID="alert-warning"
            tone="warning"
            title="游戏内代理离线"
            message="当前只读，启动游戏并启用插件注入后可穿戴预设"
            actionLabel="重试"
            actionTestID="alert-warning-action"
            onAction={() => alertCount.update((value) => value + 1)}
          />
          <AlertBanner testID="alert-danger" tone="danger" message="游戏资料包校验失败，请重新下载" />
          <View testID="alert-count">
            <Text>{String(alertCount())}</Text>
          </View>
        </View>

        <View style={{ width: 640, gap: SPACE_2 }}>
          <PageTabs
            label="资料库分类"
            testIDPrefix="probe-tab"
            value={tab()}
            options={[
              { value: "roster", label: "已拥有角色" },
              { value: "planner", label: "养成计划" },
              { value: "preset", label: "圣遗物预设" },
            ]}
            onChange={(value) => tab.set(value)}
          />
          <View testID="tab-value">
            <Text>{tab()}</Text>
          </View>
        </View>

        <View style={{ width: 640 }}>
          <DisclosureSection
            testID="probe-disclosure"
            toggleTestID="probe-disclosure-toggle"
            contentTestID="probe-disclosure-content"
            title="近 7 日游玩时间"
            summary="14 小时 25 分"
            open={disclosureOpen()}
            onToggle={() => disclosureOpen.update((value) => !value)}
          >
            <Text>2026-12-26 · 2 小时 18 分</Text>
          </DisclosureSection>
        </View>

        <View style={{ width: 760, gap: SPACE_2 }}>
          <DataTable
            testID="probe-table"
            label="祈愿明细"
            columns={columns}
            rows={sortedRows()}
            rowKey={(row) => row.id}
            selectedKey={selectedRow()}
            onRowPress={(row) => selectedRow.set(row.id)}
            sort={sort()}
            onSortChange={(next) => sort.set(next)}
          />
        </View>

        <Card testID="card-subtle-group" style={{ width: 520 }}>
          <View style={{ flexDirection: "row", gap: SPACE_2, width: "100%" }}>
            <SubtleCell
              testID="subtle-metric-a"
              labelTestID="subtle-metric-a-label"
              valueTestID="subtle-metric-a-value"
              label="五星角色"
              value="18"
              style={{ flex: 1 }}
            />
            <SubtleCell
              testID="subtle-metric-b"
              label="平均出金"
              value="59.4 抽"
              accessibilityLabel="平均出金"
              onPress={() => subtleCount.update((value) => value + 1)}
              style={{ flex: 1 }}
            />
            <SubtleCell
              testID="subtle-metric-c"
              label="不歪率"
              value="66.7%"
              selected
              style={{ flex: 1 }}
            />
          </View>
          <View testID="subtle-count">
            <Text>{String(subtleCount())}</Text>
          </View>
        </Card>
        <Card nested testID="card-nested-wave2" style={{ width: 320 }}>
          <Text style={{ fontSize: 13, color: p().ink }}>卡内分组</Text>
        </Card>
      </View>
    </Scroll>
  );
}

mount(() => (
  <Window id="main">
    <PrimitivesWave2Probe />
  </Window>
));
