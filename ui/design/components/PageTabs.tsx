import { Text, View, reduceMotion } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { focusRing } from "./internal";
import { RADIUS_CONTROL, RADIUS_INDICATOR, SPACE_1, SPACE_2, SPACE_3, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { CONTROL } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/**
 * Shared underline page-tab bar locked to the fine indicator style (no track
 * box): the active tab shows a 2px ACCENT indicator directly above a single
 * bottom hairline, switching instantly (`0ms`) for high-frequency navigation
 * and staying clearly distinct from the raised-thumb SegmentedControl.
 * Optional `count` renders a muted tabular numeral beside the label.
 */
export function PageTabs(props: {
  label: string;
  testIDPrefix: string;
  value: string;
  options: readonly { value: string; label: string; count?: number }[];
  onChange: (value: string) => void;
}) {
  return (
    <View testID={`${props.testIDPrefix}-tabs`} style={{ width: "100%", minWidth: 0 }}>
      <Tabs
        accessibilityLabel={props.label}
        orientation="horizontal"
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "flex-end",
          gap: SPACE_4,
        }}
      >
        {props.options.map((item) => {
          const selected = props.value === item.value;
          return (
            <Tab
              testID={`${props.testIDPrefix}-${item.value}`}
              selected={selected}
              onPress={() => props.onChange(item.value)}
              style={{
                paddingTop: SPACE_2,
                gap: SPACE_2,
                alignItems: "stretch",
                borderRadius: RADIUS_CONTROL,
                backgroundColor: "transparent",
                transitionProperty: "background-color",
                transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
              }}
              hoverStyle={{ backgroundColor: p().control }}
              focusVisibleStyle={focusRing()}
            >
              <View
                style={{
                  paddingHorizontal: SPACE_3,
                  flexDirection: "row",
                  alignItems: "center",
                  gap: SPACE_1,
                }}
              >
                <Text
                  style={{
                    fontSize: CONTROL,
                    fontWeight: selected ? "500" : "400",
                    color: selected ? p().ink : p().mutedInk,
                  }}
                >
                  {item.label}
                </Text>
                {item.count == null ? null : (
                  <View
                    testID={`${props.testIDPrefix}-${item.value}-count`}
                    style={{ alignItems: "center", justifyContent: "center" }}
                  >
                    <Text
                      style={{
                        fontSize: CONTROL,
                        fontWeight: "400",
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                      }}
                    >
                      {String(item.count)}
                    </Text>
                  </View>
                )}
              </View>
              <View
                testID={`${props.testIDPrefix}-indicator-${item.value}`}
                style={{
                  height: 2,
                  width: "100%",
                  borderRadius: RADIUS_INDICATOR,
                  backgroundColor: selected ? p().accent : "transparent",
                  transform: `scaleX(${selected ? 1 : 0})`,
                  transformOrigin: "center",
                }}
              />
            </Tab>
          );
        })}
      </Tabs>
      <View style={{ width: "100%", height: 1, backgroundColor: p().border, flexShrink: 0 }} />
    </View>
  );
}
