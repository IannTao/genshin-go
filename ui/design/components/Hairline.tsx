import type { StyleProp, ViewStyle } from "nsh";
import { View } from "nsh";
import { p } from "../tokens";

/** 1px hairline divider using the shared BORDER token. */
export function Hairline(props: { vertical?: boolean; style?: StyleProp<ViewStyle> }) {
  return (
    <View
      style={[
        props.vertical
          ? { width: 1, alignSelf: "stretch", backgroundColor: p().border }
          : { width: "100%", height: 1, backgroundColor: p().border },
        props.style,
      ]}
    />
  );
}
