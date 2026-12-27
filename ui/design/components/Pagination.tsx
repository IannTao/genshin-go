import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Button } from "./Button";
import { focusRing } from "./internal";
import { CONTROL_HEIGHT, RADIUS_CONTROL, SPACE_1, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { CONTROL, META } from "../typography";
import { MOTION_HOVER_MS, MOTION_NONE_MS } from "../motion";

/** Shared pagination math: clamps the current page and exposes the visible page window. */
export function pageWindow(page: number, pageCount: number, radius = 2): number[] {
  const count = Math.max(1, pageCount);
  const current = Math.min(Math.max(page, 0), count - 1);
  const start = Math.max(0, Math.min(current - radius, count - (radius * 2 + 1)));
  const end = Math.min(count, start + radius * 2 + 1);
  const pages: number[] = [];
  for (let i = start; i < end; i += 1) pages.push(i);
  return pages;
}

const FULL_PAGE_LIMIT = 7;

type PageItem =
  | { kind: "page"; key: string; page: number }
  | { kind: "ellipsis"; key: string };

/**
 * Turns `pageWindow` into compact page controls: short page counts show every
 * page; long counts always keep the first and last page, the current page's
 * neighbors and an ellipsis for each omitted run.
 */
function pageItems(page: number, pageCount: number): PageItem[] {
  const count = Math.max(1, pageCount);
  const current = Math.min(Math.max(page, 0), count - 1);
  if (count <= FULL_PAGE_LIMIT) {
    const pages: PageItem[] = [];
    for (let i = 0; i < count; i += 1) {
      pages.push({ kind: "page", key: `page-${i}`, page: i });
    }
    return pages;
  }
  const window = pageWindow(current, count);
  const first = 0;
  const last = count - 1;
  const items: PageItem[] = [];
  if (window[0] > first) {
    items.push({ kind: "page", key: `page-${first}`, page: first });
    if (window[0] > first + 1) {
      items.push({ kind: "ellipsis", key: "ellipsis-left" });
    }
  }
  for (const value of window) {
    items.push({ kind: "page", key: `page-${value}`, page: value });
  }
  if (window[window.length - 1] < last) {
    if (window[window.length - 1] < last - 1) {
      items.push({ kind: "ellipsis", key: "ellipsis-right" });
    }
    items.push({ kind: "page", key: `page-${last}`, page: last });
  }
  return items;
}

/**
 * Shared pager with previous/next buttons, numbered page jumps and a tabular
 * page readout. Long lists keep the first/last page and the current page's
 * neighbors with ellipses; the current page uses the shared navActive surface
 * and exposes `aria-current="page"`. Buttons never shrink, and the row wraps
 * within narrow cards and the 760px window. Callers keep their established
 * labels and test ids while sharing the 36px button geometry and clamping.
 */
export function Pagination(props: {
  page: number;
  pageCount: number;
  onChange: (page: number) => void;
  testID?: string;
  status?: string;
  statusTestID?: string;
  showStatus?: boolean;
  hideDisabled?: boolean;
  prevLabel?: string;
  nextLabel?: string;
  prevTestID?: string;
  nextTestID?: string;
}) {
  // Read props inside closures so every binding updates with `page` / `pageCount`.
  const count = () => Math.max(1, props.pageCount);
  const current = () => Math.min(Math.max(props.page, 0), count() - 1);
  const defaultStatus = () => `第 ${current() + 1}/${count()} 页`;
  const prevTestID = () => props.prevTestID ?? (props.testID ? `${props.testID}-prev` : undefined);
  const nextTestID = () => props.nextTestID ?? (props.testID ? `${props.testID}-next` : undefined);
  const pageTestID = (page: number) =>
    props.testID ? `${props.testID}-page-${page + 1}` : undefined;
  return (
    <View
      testID={props.testID}
      role="navigation"
      accessibilityLabel="分页"
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "center",
        gap: SPACE_2,
      }}
    >
      {!props.hideDisabled || current() > 0 ? (
        <Button
          label={props.prevLabel ?? "上一页"}
          variant="secondary"
          disabled={current() <= 0}
          testID={prevTestID()}
          style={{ flexShrink: 0 }}
          onPress={() => props.onChange(Math.max(0, current() - 1))}
        />
      ) : null}
      {count() > 1 ? (
        <View
          style={{
            minWidth: 0,
            maxWidth: "100%",
            flexShrink: 1,
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_1,
          }}
        >
          <Each of={pageItems(current(), count())} key={(item) => item.key}>
            {(item) => {
              const page = () => {
                const value = item();
                return value.kind === "page" ? value.page : 0;
              };
              const isCurrent = () =>
                item().kind === "page" && page() === current();
              return item().kind === "ellipsis" ? (
                <Text
                  accessibilityLabel="省略的页码"
                  style={{
                    height: CONTROL_HEIGHT,
                    flexShrink: 0,
                    paddingHorizontal: SPACE_1,
                    fontSize: CONTROL,
                    color: p().mutedInk,
                  }}
                >
                  …
                </Text>
              ) : (
                <BaseButton
                  testID={pageTestID(page())}
                  role="button"
                  selected={isCurrent()}
                  accessibilityLabel={
                    isCurrent()
                      ? `第 ${page() + 1} 页，当前页`
                      : `第 ${page() + 1} 页`
                  }
                  accessibilityState={
                    isCurrent()
                      ? { current: "page", selected: true }
                      : { selected: false }
                  }
                  onPress={() => {
                    if (!isCurrent()) props.onChange(page());
                  }}
                  style={{
                    minWidth: CONTROL_HEIGHT,
                    minHeight: CONTROL_HEIGHT,
                    flexShrink: 0,
                    flexDirection: "row",
                    alignItems: "center",
                    justifyContent: "center",
                    paddingHorizontal: SPACE_2,
                    paddingVertical: SPACE_1,
                    borderRadius: RADIUS_CONTROL,
                    borderWidth: 1,
                    borderColor: p().border,
                    backgroundColor: isCurrent() ? p().navActiveBg : p().card,
                    transitionProperty: "background-color",
                    transitionDuration: reduceMotion() ? MOTION_NONE_MS : MOTION_HOVER_MS,
                  }}
                  hoverStyle={{
                    backgroundColor: isCurrent() ? p().navActiveBg : p().controlHoverBg,
                  }}
                  activeStyle={{
                    backgroundColor: isCurrent() ? p().navActiveBg : p().buttonPressBg,
                    transform: reduceMotion() ? undefined : "scale(0.97)",
                  }}
                  focusVisibleStyle={focusRing()}
                >
                  <Text
                    style={{
                      fontSize: CONTROL,
                      fontWeight: "500",
                      color: isCurrent() ? p().navActiveInk : p().ink,
                      fontVariant: ["tabular-nums"],
                    }}
                  >
                    {String(page() + 1)}
                  </Text>
                </BaseButton>
              );
            }}
          </Each>
        </View>
      ) : null}
      {!props.hideDisabled || current() < count() - 1 ? (
        <Button
          label={props.nextLabel ?? "下一页"}
          variant="secondary"
          disabled={current() >= count() - 1}
          testID={nextTestID()}
          style={{ flexShrink: 0 }}
          onPress={() => props.onChange(Math.min(count() - 1, current() + 1))}
        />
      ) : null}
      {props.showStatus !== false ? (
        <Text
          testID={props.statusTestID}
          style={{
            flexShrink: 1,
            minWidth: 0,
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.status ?? defaultStatus()}
        </Text>
      ) : null}
    </View>
  );
}
