//! Isolated probe for shared Pagination keyboard and 760px narrow-window contracts.
import { View, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { Pagination, TextInput } from "../../ui/design/components";
import { SPACE_4 } from "../../ui/design/spacing";
import { p } from "../../ui/design/tokens";

function PaginationFixture() {
  const page = signal(9);
  const query = signal("");
  return (
    <View
      testID="pagination-fixture"
      style={{
        flex: 1,
        minWidth: 0,
        padding: SPACE_4,
        gap: SPACE_4,
        alignItems: "stretch",
        backgroundColor: p().paper,
      }}
    >
      <TextInput
        testID="pager-focus-anchor"
        accessibilityLabel="分页测试锚点"
        value={query()}
        onChange={({ value }) => query.set(value)}
        style={{ width: 200 }}
      />
      <Pagination
        testID="fixture-pager"
        page={page()}
        pageCount={20}
        status={`第 ${page() + 1}/20 页`}
        statusTestID="fixture-pager-status"
        onChange={(next) => page.set(next)}
      />
    </View>
  );
}

mount(() => (
  <Window id="main">
    <PaginationFixture />
  </Window>
));
