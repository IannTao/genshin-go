//! Isolated probe entry for the real-Windows ConfirmDialog keyboard contract test.

import { Text, View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { Button, ConfirmDialog } from "../../ui/design/components";
import { SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";
import { BODY } from "../../ui/design/typography";

function Probe() {
  const open = signal(false);
  const result = signal("待处理");
  return (
    <View
      testID="confirm-probe"
      style={{
        flex: 1,
        padding: SPACE_4,
        gap: SPACE_4,
        backgroundColor: p().paper,
        alignItems: "flex-start",
      }}
    >
      <Button
        testID="confirm-trigger"
        label="删除记录"
        variant="danger"
        onPress={() => open.set(true)}
      />
      <Text testID="confirm-result" style={{ fontSize: BODY, color: p().ink }}>
        {result()}
      </Text>
      <ConfirmDialog
        testID="confirm-dialog"
        open={open()}
        title="确认删除历史记录？"
        description="删除后无法恢复，本机保存的抽卡记录将被清空。"
        confirmLabel="删除"
        destructive
        onCancel={() => {
          open.set(false);
          result.set("已取消");
        }}
        onConfirm={() => {
          open.set(false);
          result.set("已删除");
        }}
      />
    </View>
  );
}

mount(() => (
  <Window id="main">
    <Probe />
  </Window>
));
