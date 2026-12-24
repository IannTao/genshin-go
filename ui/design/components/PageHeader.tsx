import type { JSX } from "nsh";
import { Text, View } from "nsh";
import { SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { PAGE_TITLE } from "../typography";

/** Unified page title row: 30px title on the left and optional actions on the right. */
export function PageHeader(props: {
  title: string;
  actions?: JSX.Element;
  testID?: string;
}) {
  return (
    <View
      testID={props.testID ?? "launcher-page-title"}
      style={{
        width: "100%",
        minWidth: 0,
        flexDirection: "row",
        flexWrap: "wrap",
        alignItems: "flex-start",
        gap: SPACE_3,
      }}
    >
      <View style={{ flex: 1, minWidth: 0 }}>
        <Text
          role="header"
          accessibilityLevel={1}
          style={{ fontSize: PAGE_TITLE, color: p().ink }}
        >
          {props.title}
        </Text>
      </View>
      {props.actions ? (
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            alignItems: "center",
            gap: SPACE_3,
            minWidth: 0,
          }}
        >
          {props.actions}
        </View>
      ) : null}
    </View>
  );
}
