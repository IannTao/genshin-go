import { Text, View, reduceMotion, signal } from "nsh";
import { Icon, ICON_SMALL } from "./Icon";
import { ICON_CHECK } from "../icons";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";
import { EASE_OUT_SOFT_CSS } from "../motion";

export type StepIndicatorVariant = "stops" | "numbered";

export interface StepIndicatorStep {
  label: string;
  testID?: string;
}

/**
 * Horizontal process steps with equal columns and a GPU scaleX connector fill
 * (240ms ease-out, skipped when motion is reduced). `stops` shows an accent
 * dot in the current ring, while `numbered` shows step numbers inside rings;
 * completed steps receive a restrained accent fill and check mark. Each row
 * exposes `role="list"` with the active step marked as `current: "step"`.
 */
export function StepIndicator(props: {
  steps: readonly StepIndicatorStep[];
  current: number;
  variant?: StepIndicatorVariant;
  label?: string;
  testID?: string;
}) {
  const columnWidth = signal(0);
  const count = () => props.steps.length;
  const activeIndex = () =>
    Math.max(0, Math.min(Number.isFinite(props.current) ? Math.round(props.current) : 0, count()));
  const isDone = (index: number) => index < activeIndex();
  const isCurrent = (index: number) => index === activeIndex();
  const isReached = (index: number) => index <= activeIndex();
  const numbered = () => props.variant === "numbered";
  const lineLeft = () => -columnWidth() / 2 + 22;
  const lineWidth = () => Math.max(0, columnWidth() - 44);
  const motionMs = (ms: number) => (reduceMotion() ? 0 : ms);
  return (
    <View
      testID={props.testID}
      role="list"
      accessibilityLabel={props.label ?? "步骤"}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        alignItems: "flex-start",
      }}
    >
      <Each of={props.steps} key="index">
        {(step, index) => {
          const done = () => isDone(index());
          const current = () => isCurrent(index());
          const reached = () => isReached(index());
          return (
            <View
              testID={step().testID ?? (props.testID ? `${props.testID}-step-${index()}` : undefined)}
              role="group"
              accessibilityLabel={`${index() + 1} / ${count()} ${step().label}`}
              accessibilityState={{
                current: current() ? "step" : undefined,
              }}
              onLayout={(event) => {
                const measured = event.bounds.size.width;
                if (measured > 0 && Math.abs(measured - columnWidth()) > 0.5) {
                  columnWidth.set(measured);
                }
              }}
              style={{
                flex: 1,
                minWidth: 0,
                position: "relative",
                flexDirection: "column",
                alignItems: "center",
                gap: 8,
              }}
            >
              <If when={index() > 0}>
                <View
                  style={{
                    position: "absolute",
                    top: 13,
                    left: lineLeft(),
                    width: lineWidth(),
                    height: 2,
                    borderRadius: RADIUS_CAPSULE,
                    backgroundColor: p().border,
                    overflow: "hidden",
                  }}
                >
                  <View
                    style={{
                      width: "100%",
                      height: "100%",
                      backgroundColor: p().accent,
                      transformOrigin: "left center",
                      transform: `scaleX(${reached() ? 1 : 0})`,
                      transitionProperty: "transform",
                      transitionDuration: motionMs(240),
                      transitionTimingFunction: "ease-out",
                    }}
                  />
                </View>
              </If>
              <View
                style={{
                  width: 28,
                  height: 28,
                  borderRadius: RADIUS_CAPSULE,
                  borderWidth: 1.5,
                  borderColor: done() || current() ? p().accent : p().border,
                  backgroundColor: done() ? p().accent : p().card,
                  alignItems: "center",
                  justifyContent: "center",
                  flexShrink: 0,
                }}
              >
                <If when={numbered()}>
                  <Text
                    style={{
                      fontSize: META,
                      fontWeight: "600",
                      color: current() ? p().ink : p().mutedInk,
                      fontVariant: ["tabular-nums"],
                      opacity: done() ? 0 : 1,
                      transitionProperty: "opacity",
                      transitionDuration: motionMs(120),
                    }}
                  >
                    {String(index() + 1)}
                  </Text>
                </If>
                <If when={!numbered()}>
                  <View
                    style={{
                      width: 8,
                      height: 8,
                      borderRadius: RADIUS_CAPSULE,
                      backgroundColor: p().accent,
                      transform: `scale(${current() ? 1 : 0})`,
                      transitionProperty: "transform",
                      transitionDuration: motionMs(180),
                      transitionTimingFunction: EASE_OUT_SOFT_CSS,
                    }}
                  />
                </If>
                <View
                  style={{
                    position: "absolute",
                    alignItems: "center",
                    justifyContent: "center",
                    opacity: done() ? 1 : 0,
                    transform: `scale(${done() ? 1 : 0.5})`,
                    transitionProperty: "transform, opacity",
                    transitionDuration: motionMs(180),
                    transitionTimingFunction: EASE_OUT_SOFT_CSS,
                  }}
                >
                  <Icon markup={ICON_CHECK} color={p().primaryInk} size={ICON_SMALL} />
                </View>
              </View>
              <If when={!numbered()}>
                <Text
                  style={{
                    fontSize: META,
                    fontWeight: "500",
                    color: done() || current() ? p().ink : p().mutedInk,
                    textAlign: "center",
                    numberOfLines: 1,
                    textOverflow: "ellipsis",
                  }}
                >
                  {step().label}
                </Text>
              </If>
            </View>
          );
        }}
      </Each>
    </View>
  );
}
