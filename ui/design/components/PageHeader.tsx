import type { JSX } from "nsh";
import { Text, View } from "nsh";
import { SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { META, PAGE_TITLE } from "../typography";

/** Unified page title row: 30px title with optional metadata on the left and actions on the right. */
export function PageHeader(props: {
  title: string;
  meta?: string;
  metaTestID?: string;
  metaControl?: JSX.Element;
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
      <View
        style={{
          flex: 1,
          minWidth: 0,
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: props.metaControl ? "center" : "baseline",
          gap: SPACE_3,
        }}
      >
        <Text
          role="header"
          accessibilityLevel={1}
          style={{ fontSize: PAGE_TITLE, color: p().ink }}
        >
          {props.title}
        </Text>
        {props.meta ? (
          <Text
            testID={props.metaTestID}
            style={{
              fontSize: META,
              color: p().mutedInk,
              fontVariant: ["tabular-nums"],
            }}
          >
            {props.meta}
          </Text>
        ) : null}
        {props.metaControl ?? null}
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
