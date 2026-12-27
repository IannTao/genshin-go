import type { JSX, ViewStyle } from "nsh";
import { Text, View, reduceMotion } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { ICON_CHEVRON_DOWN, ICON_CHEVRON_UP } from "../icons";
import { Icon } from "./Icon";
import { focusRing } from "./internal";
import { MICRO, RADIUS_CONTROL, RADIUS_INNER, SPACE_1, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { BODY, META } from "../typography";

export const DATATABLE_HEADER_HEIGHT = 36;
export const DATATABLE_ROW_HEIGHT = 38;

export interface DataTableSort {
  key: string;
  direction: "asc" | "desc";
}

export interface DataTableColumn<T> {
  key: string;
  label: string;
  numeric?: boolean;
  sortable?: boolean;
  flex?: number;
  minWidth?: number;
  value?: (row: T) => string;
  render?: (row: T, state: { selected: boolean }) => JSX.Element;
}

/**
 * Shared flat data table: a 6px-radius 1px BORDER frame, 36px TABLE_HEADER
 * sortable header cells and 38px compact rows. Numeric columns align right
 * with `tabular-nums`; selected rows use only `navActiveBg` / `navActiveInk`
 * on the full row surface (never a leading vertical bar) and expose
 * `selected`. Sorting is controlled through `sort` / `onSortChange`. Long
 * virtualized data sets stay on the `List` primitive rather than this table.
 */
export function DataTable<T>(props: {
  label: string;
  columns: readonly DataTableColumn<T>[];
  rows: readonly T[];
  rowKey: (row: T) => string | number;
  selectedKey?: string | number | null;
  onRowPress?: (row: T) => void;
  sort?: DataTableSort | null;
  onSortChange?: (sort: DataTableSort) => void;
  testID?: string;
  rowTestID?: (row: T) => string;
  minWidth?: number;
}) {
  const selected = (row: T) =>
    props.selectedKey != null && String(props.selectedKey) === String(props.rowKey(row));
  const cellWidth = (column: DataTableColumn<T>) => ({
    flex: column.flex ?? 1,
    minWidth: column.minWidth ?? 0,
  });
  const cellAlign = (column: DataTableColumn<T>) =>
    column.numeric === true ? "flex-end" : "flex-start";
  const headerCellTestID = (column: DataTableColumn<T>) =>
    props.testID ? `${props.testID}-header-${column.key}` : undefined;
  const sortTestID = (column: DataTableColumn<T>) =>
    props.testID ? `${props.testID}-sort-${column.key}` : undefined;
  const rowTestID = (row: T) =>
    props.rowTestID
      ? props.rowTestID(row)
      : props.testID
        ? `${props.testID}-row-${String(props.rowKey(row))}`
        : undefined;
  const cellTestID = (row: T, column: DataTableColumn<T>) =>
    props.testID
      ? `${props.testID}-cell-${String(props.rowKey(row))}-${column.key}`
      : undefined;
  const renderCell = (row: T, column: DataTableColumn<T>) => {
    if (column.render) {
      return column.render(row, { selected: selected(row) });
    }
    return (
      <Text
        testID={cellTestID(row, column) ? `${cellTestID(row, column)}-text` : undefined}
        style={{
          minWidth: 0,
          fontSize: BODY,
          fontWeight: selected(row) ? "500" : "400",
          color: selected(row) ? p().navActiveInk : p().ink,
          fontVariant: ["tabular-nums"],
          textAlign: column.numeric === true ? "right" : "left",
          numberOfLines: 1,
          textOverflow: "ellipsis",
        }}
      >
        {column.value ? column.value(row) : ""}
      </Text>
    );
  };
  return (
    <View
      testID={props.testID}
      role="table"
      accessibilityLabel={props.label}
      style={{
        width: "100%",
        minWidth: props.minWidth ?? 0,
        borderRadius: RADIUS_CONTROL,
        borderWidth: 1,
        borderColor: p().border,
        backgroundColor: p().card,
        overflow: "hidden",
      }}
    >
      <View
        testID={props.testID ? `${props.testID}-head` : undefined}
        role="row"
        style={{
          width: "100%",
          minWidth: 0,
          height: DATATABLE_HEADER_HEIGHT,
          flexDirection: "row",
          alignItems: "stretch",
          backgroundColor: p().tableHeader,
          borderBottomWidth: 1,
          borderColor: p().border,
        }}
      >
        <Each of={props.columns} key={(column) => column.key}>
          {(column) => {
            const current = column();
            const active = () => props.sort?.key === current.key;
            const direction = () => (active() ? props.sort?.direction : undefined);
            return (
              <View
                testID={headerCellTestID(current)}
                role="columnheader"
                style={{
                  ...cellWidth(current),
                  flexDirection: "row",
                  alignItems: "center",
                  justifyContent: cellAlign(current),
                  paddingHorizontal: SPACE_3,
                }}
              >
                <If
                  when={current.sortable === true}
                  else={
                    <Text
                      style={{
                        fontSize: META,
                        fontWeight: "600",
                        color: p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                      }}
                    >
                      {current.label}
                    </Text>
                  }
                >
                  <BaseButton
                    testID={sortTestID(current)}
                    role="button"
                    accessibilityLabel={`按${current.label}排序`}
                    accessibilityState={{ pressed: active() }}
                    onPress={() => {
                      const same = props.sort?.key === current.key;
                      const next: "asc" | "desc" =
                        same && props.sort?.direction === "desc" ? "asc" : "desc";
                      props.onSortChange?.({ key: current.key, direction: next });
                    }}
                    style={{
                      minHeight: 28,
                      paddingHorizontal: SPACE_1,
                      paddingVertical: MICRO,
                      borderRadius: RADIUS_INNER,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: SPACE_1,
                      backgroundColor: "transparent",
                      transitionProperty: "background-color",
                      transitionDuration: reduceMotion() ? 0 : 120,
                    }}
                    hoverStyle={{ backgroundColor: p().controlHoverBg }}
                    activeStyle={{ backgroundColor: p().buttonPressBg }}
                    focusVisibleStyle={focusRing()}
                  >
                    <Text
                      style={{
                        fontSize: META,
                        fontWeight: "600",
                        color: active() ? p().ink : p().mutedInk,
                        fontVariant: ["tabular-nums"],
                        numberOfLines: 1,
                      }}
                    >
                      {current.label}
                    </Text>
                    <Icon
                      markup={
                        direction() === "asc" ? ICON_CHEVRON_UP : ICON_CHEVRON_DOWN
                      }
                      color={active() ? p().ink : p().mutedInk}
                      size={14}
                    />
                  </BaseButton>
                </If>
              </View>
            );
          }}
        </Each>
      </View>
      <Each of={props.rows} key={(row) => String(props.rowKey(row))}>
        {(row, index) => {
          const item = row();
          const isSelected = () => selected(item);
          const last = () => index() === props.rows.length - 1;
          const rowStyle = (): ViewStyle => ({
            width: "100%",
            minWidth: 0,
            height: DATATABLE_ROW_HEIGHT,
            flexDirection: "row",
            alignItems: "stretch",
            backgroundColor: isSelected() ? p().navActiveBg : "transparent",
            borderBottomWidth: last() ? 0 : 1,
            borderBottomColor: p().border,
            transitionProperty: "background-color",
            transitionDuration: reduceMotion() ? 0 : 100,
          });
          const cells = (
            <Each of={props.columns} key={(column) => column.key}>
              {(column) => {
                const spec = column();
                const testID = cellTestID(item, spec);
                return (
                  <View
                    testID={testID}
                    role="cell"
                    style={{
                      ...cellWidth(spec),
                      flexDirection: "row",
                      alignItems: "center",
                      justifyContent: cellAlign(spec),
                      paddingHorizontal: SPACE_3,
                    }}
                  >
                    {spec.render
                      ? spec.render(item, { selected: isSelected() })
                      : renderCell(item, spec)}
                  </View>
                );
              }}
            </Each>
          );
          if (props.onRowPress) {
            return (
              <BaseButton
                testID={rowTestID(item)}
                role="row"
                selected={isSelected()}
                accessibilityState={{ selected: isSelected() }}
                onPress={() => props.onRowPress?.(item)}
                style={rowStyle()}
                hoverStyle={{
                  backgroundColor: isSelected() ? p().navActiveBg : p().navHoverBg,
                }}
                activeStyle={{
                  backgroundColor: isSelected() ? p().navActiveBg : p().buttonPressBg,
                }}
                focusVisibleStyle={focusRing()}
              >
                {cells}
              </BaseButton>
            );
          }
          return (
            <View
              testID={rowTestID(item)}
              role="row"
              accessibilityState={{ selected: isSelected() }}
              style={rowStyle()}
            >
              {cells}
            </View>
          );
        }}
      </Each>
    </View>
  );
}
