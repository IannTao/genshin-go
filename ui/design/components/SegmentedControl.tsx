import type { ViewRef } from "nsh";
import { Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, SPACE_1, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY } from "../typography";

/** Segmented single-choice control with roving arrow focus from `nsh/base`. */
export function SegmentedControl(props: {
  label: string;
  options: readonly { value: string; label: string; testID?: string }[];
  value: string;
  onChange: (value: string) => void;
  testID?: string;
}) {
  const refs: Array<ViewRef | null> = [];
  const step = (from: number, delta: number) => {
    const count = props.options.length;
    for (let offset = 1; offset <= count; offset += 1) {
      const index = (((from + delta * offset) % count) + count) % count;
      const target = refs[index];
      if (target) {
        target.focus();
        return;
      }
    }
  };
  return (
    <View
      role="tablist"
      accessibilityLabel={props.label}
      style={{
        alignSelf: "flex-start",
        flexDirection: "row",
        alignItems: "center",
        gap: 2,
        padding: 2,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().control,
      }}
    >
      {props.options.map((option, index) => (
        <View
          style={{ flexDirection: "row" }}
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
              step(index, -1);
            } else if (event.key === "ArrowRight" || event.key === "ArrowDown") {
              step(index, 1);
            }
          }}
        >
          <BaseButton
            ref={(node) => {
              refs[index] = node;
            }}
            testID={
              option.testID ??
              (props.testID ? `${props.testID}-${option.value}` : undefined)
            }
            role="tab"
            selected={props.value === option.value}
            accessibilityState={{ selected: props.value === option.value }}
            onPress={() => props.onChange(option.value)}
            style={{
              minHeight: 28,
              paddingHorizontal: SPACE_3,
              paddingVertical: SPACE_1,
              borderRadius: 4,
            }}
            selectedStyle={{ backgroundColor: p().navActiveBg }}
            hoverStyle={{ backgroundColor: p().controlHoverBg }}
            focusVisibleStyle={focusRing()}
          >
            <Text
              style={{
                fontSize: BODY,
                fontWeight: props.value === option.value ? "500" : "400",
                color: props.value === option.value ? p().navActiveInk : p().bodyInk,
                fontVariant: ["tabular-nums"],
              }}
            >
              {option.label}
            </Text>
          </BaseButton>
        </View>
      ))}
    </View>
  );
}
