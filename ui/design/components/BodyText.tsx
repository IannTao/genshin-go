import { Text } from "nsh";
import { p } from "../tokens";
import { BODY } from "../typography";

/** 12px/13px body helper text. */
export function BodyText(props: { children: string; muted?: boolean }) {
  return (
    <Text
      style={{
        fontSize: BODY,
        color: props.muted ? p().mutedInk : p().bodyInk,
      }}
    >
      {props.children}
    </Text>
  );
}
