import { Text, View } from "nsh";
import { RADIUS_CAPSULE, SPACE_2 } from "../spacing";
import { p } from "../tokens";
import { META } from "../typography";

/** Capsule rarity badge using the shared five/four/other rarity tokens. */
export function RarityBadge(props: { rarity: number; testID?: string }) {
  const colors = () => {
    const c = p();
    return props.rarity >= 5
      ? { background: c.rarityFiveBg, foreground: c.rarityFiveInk }
      : props.rarity === 4
        ? { background: c.rarityFourBg, foreground: c.rarityFourInk }
        : { background: c.rarityOtherBg, foreground: c.rarityOtherInk };
  };
  return (
    <View
      testID={props.testID}
      style={{
        flexShrink: 0,
        borderRadius: RADIUS_CAPSULE,
        paddingHorizontal: SPACE_2,
        paddingVertical: 2,
        backgroundColor: colors().background,
      }}
    >
      <Text
        style={{
          fontSize: META,
          fontWeight: "500",
          color: colors().foreground,
          fontVariant: ["tabular-nums"],
        }}
      >
        {`${props.rarity} 星`}
      </Text>
    </View>
  );
}
