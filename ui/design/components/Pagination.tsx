import { Text, View } from "nsh";
import { Button } from "./Button";
import { SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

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

/**
 * Shared pager with previous/next buttons and a tabular page readout. Callers
 * can keep their established labels and test ids while sharing the 36px
 * button geometry and boundary clamping.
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
  return (
    <View
      testID={props.testID}
      role="navigation"
      accessibilityLabel="分页"
      style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: SPACE_2 }}
    >
      {!props.hideDisabled || current() > 0 ? (
        <Button
          label={props.prevLabel ?? "上一页"}
          variant="secondary"
          disabled={current() <= 0}
          testID={prevTestID()}
          onPress={() => props.onChange(Math.max(0, current() - 1))}
        />
      ) : null}
      {props.showStatus !== false ? (
        <Text
          testID={props.statusTestID}
          style={{
            fontSize: META,
            color: p().mutedInk,
            fontVariant: ["tabular-nums"],
          }}
        >
          {props.status ?? defaultStatus()}
        </Text>
      ) : null}
      {!props.hideDisabled || current() < count() - 1 ? (
        <Button
          label={props.nextLabel ?? "下一页"}
          variant="secondary"
          disabled={current() >= count() - 1}
          testID={nextTestID()}
          onPress={() => props.onChange(Math.min(count() - 1, current() + 1))}
        />
      ) : null}
    </View>
  );
}
