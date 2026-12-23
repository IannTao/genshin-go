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

/** Pager with previous/next buttons and a tabular current-page readout. */
export function Pagination(props: {
  page: number;
  pageCount: number;
  onChange: (page: number) => void;
  testID?: string;
}) {
  const count = Math.max(1, props.pageCount);
  const current = Math.min(Math.max(props.page, 0), count - 1);
  return (
    <View
      testID={props.testID}
      role="navigation"
      accessibilityLabel="分页"
      style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: SPACE_2 }}
    >
      <Button
        label="上一页"
        variant="secondary"
        disabled={current <= 0}
        testID={props.testID ? `${props.testID}-prev` : undefined}
        onPress={() => props.onChange(Math.max(0, current - 1))}
      />
      <Text
        style={{
          fontSize: META,
          color: p().mutedInk,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`第 ${current + 1}/${count} 页`}
      </Text>
      <Button
        label="下一页"
        variant="secondary"
        disabled={current >= count - 1}
        testID={props.testID ? `${props.testID}-next` : undefined}
        onPress={() => props.onChange(Math.min(count - 1, current + 1))}
      />
    </View>
  );
}
