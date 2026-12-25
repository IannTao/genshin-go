import { Text, View, effect, signal } from "nsh";
import { SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY } from "../typography";

/**
 * Lightweight inline loading note for a page whose first snapshot is pending.
 * The note waits briefly before appearing so fast local snapshots do not flash.
 */
export function LoadingNote(props: { testID?: string; label?: string; delayMs?: number }) {
  const delay = props.delayMs ?? 180;
  const visible = signal(delay <= 0);
  effect(() => {
    if (visible() || delay <= 0) return;
    const timer = setTimeout(() => visible.set(true), delay);
    return () => clearTimeout(timer);
  });
  return (
    <View
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        minHeight: 24,
        paddingVertical: SPACE_3,
      }}
    >
      <If when={visible()}>
        <Text style={{ fontSize: BODY, color: p().mutedInk }}>
          {props.label ?? "正在读取…"}
        </Text>
      </If>
    </View>
  );
}
