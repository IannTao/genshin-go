import { Text, View, Overlay, createMotion, effect, reduceMotion, signal } from "nsh";
import { Button as BaseButton, Tooltip } from "nsh/base";
import {
  ICON_ALERT_CIRCLE,
  ICON_ALERT_TRIANGLE,
  ICON_CHECK_CIRCLE,
  ICON_DISMISS,
  ICON_INFO,
} from "../icons";
import { Icon, ICON_SMALL } from "./Icon";
import { focusRing } from "./internal";
import {
  MICRO,
  RADIUS_CONTROL,
  RADIUS_INNER,
  SPACE_1,
  SPACE_2,
  SPACE_3,
  SPACE_6,
} from "../spacing";
import { p, type Tone } from "../tokens";
import { BODY, META } from "../typography";

const MAX_TOASTS = 3;
const DEFAULT_TIMEOUT_MS = 4200;
const TOAST_WIDTH = 348;
const ENTER_MS = 180;
const EASE_OUT = [0.23, 1, 0.32, 1] as [number, number, number, number];

export interface ToastItem {
  id: number;
  tone: Tone;
  title: string;
  message: string;
  testID?: string;
  actionLabel?: string;
  actionTestID?: string;
}

export interface ToastOptions {
  tone: Tone;
  title: string;
  message: string;
  timeoutMs?: number | null;
  testID?: string;
  /** Optional trailing action button label (for example 展开查看). */
  actionLabel?: string;
  /** Optional action callback; the toast dismisses after it runs. */
  onAction?: () => void;
  actionTestID?: string;
}

const toastItems = signal<readonly ToastItem[]>([]);
const toastTimers = new Map<number, ReturnType<typeof setTimeout>>();
const toastActions = new Map<number, () => void>();
let nextToastId = 1;

function clearToastTimer(id: number) {
  const timer = toastTimers.get(id);
  if (timer == null) return;
  clearTimeout(timer);
  toastTimers.delete(id);
}

/** Pushes one non-blocking toast; keeps at most three newest entries. */
export function pushToast(options: ToastOptions): number {
  const id = nextToastId;
  nextToastId += 1;
  const item: ToastItem = {
    id,
    tone: options.tone,
    title: options.title,
    message: options.message,
    testID: options.testID,
    actionLabel: options.actionLabel,
    actionTestID: options.actionTestID,
  };
  if (options.actionLabel && options.onAction) {
    toastActions.set(id, options.onAction);
  }
  const next = [...toastItems(), item];
  if (options.testID) {
    for (const existing of next) {
      if (existing.id !== id && existing.testID === options.testID) {
        clearToastTimer(existing.id);
        toastActions.delete(existing.id);
      }
    }
  }
  const filtered = options.testID
    ? next.filter(
        (existing) => existing.id === id || existing.testID !== options.testID,
      )
    : next;
  while (filtered.length > MAX_TOASTS) {
    const dropped = filtered.shift();
    if (dropped) {
      clearToastTimer(dropped.id);
      toastActions.delete(dropped.id);
    }
  }
  toastItems.set(filtered);
  const timeout =
    options.timeoutMs === undefined
      ? options.tone === "danger"
        ? null
        : DEFAULT_TIMEOUT_MS
      : options.timeoutMs;
  if (timeout != null && timeout >= 0) {
    const timer = setTimeout(() => {
      toastTimers.delete(id);
      dismissToast(id);
    }, timeout);
    toastTimers.set(id, timer);
  }
  return id;
}

/** Dismisses one toast by id and clears its timer. */
export function dismissToast(id: number) {
  clearToastTimer(id);
  toastActions.delete(id);
  toastItems.update((list) => list.filter((item) => item.id !== id));
}

/** Clears every toast and pending timer. */
export function clearToasts() {
  for (const timer of toastTimers.values()) clearTimeout(timer);
  toastTimers.clear();
  toastActions.clear();
  toastItems.set([]);
}

/** Reads the current toast list (tracked). */
export function currentToasts(): readonly ToastItem[] {
  return toastItems();
}

function toastLook(tone: Tone) {
  const c = p();
  switch (tone) {
    case "accent":
      return {
        border: c.border,
        icon: ICON_CHECK_CIRCLE,
        iconColor: c.positiveBadgeInk,
      };
    case "warning":
      return {
        border: c.warningBorder,
        icon: ICON_ALERT_TRIANGLE,
        iconColor: c.warningBadgeInk,
      };
    case "danger":
      return {
        border: c.dangerBorder,
        icon: ICON_ALERT_CIRCLE,
        iconColor: c.dangerInk,
      };
    default:
      return {
        border: c.border,
        icon: ICON_INFO,
        iconColor: c.mutedInk,
      };
  }
}

function ToastCard(props: {
  item: ToastItem;
  onDismiss: () => void;
  onAction?: () => void;
}) {
  const motion = createMotion(
    reduceMotion()
      ? {}
      : { initial: { opacity: 0, translateY: SPACE_2, scale: 0.97 } },
  );
  effect(() => {
    if (reduceMotion()) {
      motion.opacity.set(1);
      motion.translateY.set(0);
      motion.scale.set(1);
      return;
    }
    motion.play({
      keyframes: [
        { opacity: 0, translateY: SPACE_2, scale: 0.97 },
        { opacity: 1, translateY: 0, scale: 1 },
      ],
      duration: ENTER_MS,
      easing: EASE_OUT,
    });
  });
  const look = () => toastLook(props.item.tone);
  const toastTestID = props.item.testID ?? `toast-${props.item.id}`;
  return (
    <View
      testID={toastTestID}
      role="status"
      style={[
        {
          width: "100%",
          minWidth: 0,
          pointerEvents: "auto",
          flexDirection: "row",
          alignItems: "flex-start",
          gap: SPACE_2,
          paddingHorizontal: SPACE_3,
          paddingVertical: SPACE_2,
          borderRadius: RADIUS_CONTROL,
          borderWidth: 1,
          borderColor: look().border,
          backgroundColor: p().dialogSurface,
        },
        motion.style,
      ]}
    >
      <View style={{ marginTop: MICRO, flexShrink: 0 }}>
        <Icon markup={look().icon} color={look().iconColor} size={ICON_SMALL} />
      </View>
      <View style={{ flex: 1, minWidth: 0, gap: MICRO }}>
        <Text
          style={{
            fontSize: BODY,
            fontWeight: "600",
            color: p().ink,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.item.title}
        </Text>
        <Text
          style={{
            fontSize: META,
            color: p().bodyInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.item.message}
        </Text>
      </View>
      {props.item.actionLabel && props.onAction ? (
        <BaseButton
          testID={props.item.actionTestID ?? `${toastTestID}-action`}
          role="button"
          accessibilityLabel={props.item.actionLabel}
          onPress={props.onAction}
          style={{
            minHeight: 28,
            flexShrink: 0,
            paddingHorizontal: SPACE_2,
            paddingVertical: SPACE_1,
            borderRadius: RADIUS_CONTROL,
            borderWidth: 1,
            borderColor: p().border,
            backgroundColor: p().card,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "center",
            transitionProperty: "background-color, border-color",
            transitionDuration: reduceMotion() ? 0 : 120,
          }}
          hoverStyle={{
            backgroundColor: p().buttonHoverBg,
            borderColor: p().mutedInk,
          }}
          activeStyle={{
            backgroundColor: p().buttonPressBg,
            borderColor: p().mutedInk,
            transform: reduceMotion() ? undefined : "scale(0.97)",
          }}
          focusVisibleStyle={focusRing()}
        >
          <Text
            style={{
              fontSize: BODY,
              fontWeight: "500",
              color: p().ink,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.item.actionLabel}
          </Text>
        </BaseButton>
      ) : null}
      <BaseButton
        testID={`${toastTestID}-dismiss`}
        role="button"
        accessibilityLabel="关闭提示"
        accessibilityHint="关闭提示"
        tooltip={
          <Tooltip
            delay={150}
            placement="bottom"
            style={{
              backgroundColor: p().tooltipBg,
              borderRadius: RADIUS_CONTROL,
              paddingHorizontal: SPACE_2,
              paddingVertical: SPACE_1,
              borderWidth: 1,
              borderColor: p().border,
            }}
          >
            <Text style={{ fontSize: META, color: p().tooltipInk }}>关闭提示</Text>
          </Tooltip>
        }
        onPress={props.onDismiss}
        style={{
          width: 24,
          height: 24,
          flexShrink: 0,
          borderRadius: RADIUS_INNER,
          alignItems: "center",
          justifyContent: "center",
          backgroundColor: "transparent",
          transitionProperty: "background-color",
          transitionDuration: reduceMotion() ? 0 : 120,
        }}
        hoverStyle={{ backgroundColor: p().navHoverBg }}
        activeStyle={{ backgroundColor: p().buttonPressBg }}
        focusVisibleStyle={focusRing()}
      >
        <Icon markup={ICON_DISMISS} color={p().mutedInk} size={14} />
      </BaseButton>
    </View>
  );
}

/**
 * Bottom-right non-blocking toast stack. Shows at most three newest toasts
 * above the page content without blocking the page or primary actions, with a
 * manual close button on every entry (danger toasts never auto-dismiss).
 * Defaults to the shared toast store; `toasts`/`onDismiss` may override it for
 * controlled fixtures or tests.
 */
export function ToastStack(props: {
  testID?: string;
  toasts?: readonly ToastItem[];
  onDismiss?: (id: number) => void;
}) {
  const items = () => {
    const source = props.toasts ?? currentToasts();
    return source.length > MAX_TOASTS ? source.slice(source.length - MAX_TOASTS) : source;
  };
  const dismiss = (id: number) => {
    if (props.onDismiss) props.onDismiss(id);
    else dismissToast(id);
  };
  return (
    <If when={items().length > 0}>
      <Overlay
        testID={props.testID ?? "launcher-toasts"}
        style={{
          position: "fixed",
          right: SPACE_6,
          bottom: SPACE_6,
          width: TOAST_WIDTH,
          gap: SPACE_2,
          alignItems: "stretch",
          pointerEvents: "box-none",
          zIndex: 110,
        }}
      >
        <Each of={items()} key={(item) => item.id}>
          {(item) => (
            <ToastCard
              item={item()}
              onDismiss={() => dismiss(item().id)}
              onAction={() => {
                const action = toastActions.get(item().id);
                dismiss(item().id);
                action?.();
              }}
            />
          )}
        </Each>
      </Overlay>
    </If>
  );
}
