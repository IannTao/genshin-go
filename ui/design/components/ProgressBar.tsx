import { Text, View, reduceMotion } from "nsh";
import { RADIUS_CAPSULE, RADIUS_INDICATOR, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { BODY, META } from "../typography";
import { EASE_OUT_SOFT_CSS, MOTION_NONE_MS, MOTION_TOAST_EXIT_MS } from "../motion";

/**
 * Linear capsule progress bar. The 4px `thin` and 8px regular tracks animate
 * the fill with GPU scaleX over 200ms ease-out (configurable via `motionMs`,
 * with 0ms for high-frequency refresh and reduced motion). Optional top label
 * rows show a right-aligned tabular percentage or custom value label, and
 * `segments` renders a discrete segmented variant. Flat zero-shadow surface.
 */
export function ProgressBar(props: {
  value: number;
  tone?: "accent" | "warning" | "danger" | "muted";
  /** Accessible description when a visible title is absent or differs. */
  label?: string;
  /** Optional visible top-left label; shows the header row with readout. */
  title?: string;
  /** Optional right-side readout overriding the automatic percentage. */
  valueLabel?: string;
  thin?: boolean;
  segments?: number;
  motionMs?: number;
  testID?: string;
}) {
  const clamped = () =>
    Math.min(1, Math.max(0, Number.isFinite(props.value) ? props.value : 0));
  const fill = () => {
    const c = p();
    switch (props.tone) {
      case "warning":
        return c.warningBadgeInk;
      case "danger":
        return c.dangerInk;
      case "muted":
        return c.mutedInk;
      default:
        return c.accent;
    }
  };
  const duration = () => (reduceMotion() ? MOTION_NONE_MS : props.motionMs ?? 200);
  const valueText = () =>
    props.valueLabel ?? `${Math.round(clamped() * 100)}%`;
  const showHeader = () => props.title != null || props.valueLabel != null;
  const segmentCount = () =>
    props.segments != null && props.segments >= 2 ? Math.round(props.segments) : 0;
  const trackHeight = () => (props.thin ? 4 : 8);
  const litSegments = () => Math.round(clamped() * segmentCount());
  return (
    <View
      testID={props.testID}
      role="progressbar"
      accessibilityLabel={props.label ?? props.title ?? "进度"}
      accessibilityValue={{
        min: 0,
        max: 100,
        now: Math.round(clamped() * 100),
      }}
      style={{
        width: "100%",
        minWidth: 0,
        gap: SPACE_1,
      }}
    >
      {showHeader() ? (
        <View
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: SPACE_2,
          }}
        >
          {props.title != null ? (
            <Text
              style={{
                flexShrink: 1,
                minWidth: 0,
                fontSize: BODY,
                fontWeight: "500",
                color: p().ink,
                numberOfLines: 1,
                textOverflow: "ellipsis",
              }}
            >
              {props.title}
            </Text>
          ) : (
            <View style={{ flex: 1, minWidth: 0 }} />
          )}
          <Text
            style={{
              flexShrink: 0,
              fontSize: META,
              fontWeight: "500",
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {valueText()}
          </Text>
        </View>
      ) : null}
      {segmentCount() > 0 ? (
        <View
          testID={props.testID ? `${props.testID}-segments` : undefined}
          style={{
            width: "100%",
            minWidth: 0,
            flexDirection: "row",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <Each of={Array.from({ length: segmentCount() }, (_, index) => index)} key="index">
            {(index) => (
              <View
                testID={
                  props.testID ? `${props.testID}-segment-${index()}` : undefined
                }
                style={{
                  flex: 1,
                  height: 6,
                  borderRadius: RADIUS_INDICATOR,
                  backgroundColor:
                    index() < litSegments() ? fill() : p().progressTrack,
                  transitionProperty: "background-color",
                  transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_TOAST_EXIT_MS,
                  transitionTimingFunction: "ease-out",
                }}
              />
            )}
          </Each>
        </View>
      ) : (
        <View
          testID={props.testID ? `${props.testID}-track` : undefined}
          style={{
            width: "100%",
            height: trackHeight(),
            borderRadius: RADIUS_CAPSULE,
            backgroundColor: p().progressTrack,
            overflow: "hidden",
          }}
        >
          <View
            testID={props.testID ? `${props.testID}-fill` : undefined}
            style={{
              width: "100%",
              height: "100%",
              borderRadius: RADIUS_CAPSULE,
              backgroundColor: fill(),
              transformOrigin: "left center",
              transform: `scaleX(${clamped()})`,
              transitionProperty: "transform, background-color",
              transitionDuration: duration(),
              transitionTimingFunction: EASE_OUT_SOFT_CSS,
            }}
          />
        </View>
      )}
    </View>
  );
}
