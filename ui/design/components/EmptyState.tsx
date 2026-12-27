import type { JSX } from "nsh";
import { Text, View } from "nsh";
import { Card } from "./Card";
import { Icon, ICON_LARGE } from "./Icon";
import { SPACE_2, SPACE_3, SPACE_4 } from "../spacing";
import { p } from "../tokens";
import { BODY, CARD_HEADING } from "../typography";

/**
 * Empty or unavailable state card. The title carries the concise reason;
 * optional `message` is only for one short actionable sentence and must never
 * restate the title, teach controls, or mention implementation details.
 */
export function EmptyState(props: {
  testID?: string;
  icon?: string;
  title: string;
  message?: string;
  action?: JSX.Element;
  centered?: boolean;
}) {
  const centered = () => props.centered === true;
  return (
    <Card
      testID={props.testID}
      style={{
        width: "100%",
        minWidth: 0,
        padding: SPACE_4,
        gap: SPACE_3,
        alignItems: centered() ? "center" : "flex-start",
      }}
    >
      {props.icon ? <Icon markup={props.icon} color={p().mutedInk} size={ICON_LARGE} /> : null}
      <Text
        role="header"
        accessibilityLevel={2}
        style={{
          width: "100%",
          minWidth: 0,
          fontSize: CARD_HEADING,
          fontWeight: "600",
          color: p().ink,
          textAlign: centered() ? "center" : "left",
        }}
      >
        {props.title}
      </Text>
      {props.message ? (
        <Text
          style={{
            width: "100%",
            minWidth: 0,
            fontSize: BODY,
            color: p().mutedInk,
            textAlign: centered() ? "center" : "left",
          }}
        >
          {props.message}
        </Text>
      ) : null}
      {props.action ? (
        <View
          style={{
            flexDirection: "row",
            flexWrap: "wrap",
            gap: SPACE_2,
            justifyContent: centered() ? "center" : "flex-start",
          }}
        >
          {props.action}
        </View>
      ) : null}
    </Card>
  );
}
