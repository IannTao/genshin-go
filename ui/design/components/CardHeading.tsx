import { Text } from "nsh";
import { p } from "../tokens";
import { CARD_HEADING } from "../typography";

/** 16px semibold card or section heading. No subtitle slot: headings stand alone. */
export function CardHeading(props: { children: string; testID?: string }) {
  return (
    <Text
      testID={props.testID}
      role="header"
      accessibilityLevel={2}
      style={{ fontSize: CARD_HEADING, fontWeight: "600", color: p().ink }}
    >
      {props.children}
    </Text>
  );
}
