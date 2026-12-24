import { Image, View } from "nsh";
import { RADIUS_CONTROL } from "../spacing";
import { normalizeRarity, p, rarityIconColors } from "../tokens";
import { Icon, ICON_LARGE, ICON_MEDIUM, ICON_SMALL } from "./Icon";

export const RARITY_ICON_SMALL = 20;
export const RARITY_ICON_MEDIUM = 40;
export const RARITY_ICON_LARGE = 56;
export const RARITY_ICON_HERO = 72;

export interface RarityIconProps {
  rarity?: number | null;
  size?: number;
  src?: string | null;
  placeholder: string;
  testID?: string;
  imageTestID?: string;
  placeholderTestID?: string;
  accessibilityLabel?: string;
}

/** Flat square icon slot tinted by the entry's 1–5 star rarity tokens. */
export function RarityIcon(props: RarityIconProps) {
  const size = props.size ?? RARITY_ICON_MEDIUM;
  const iconSize = size >= 48 ? ICON_LARGE : size >= 32 ? ICON_MEDIUM : ICON_SMALL;
  const colors = () => rarityIconColors(p(), props.rarity);
  const label = () => {
    if (props.accessibilityLabel) return props.accessibilityLabel;
    const rarity = normalizeRarity(props.rarity);
    return rarity ? `${rarity} 星图标` : "图标";
  };
  return (
    <View
      testID={props.testID}
      accessibilityLabel={label()}
      style={{
        width: size,
        height: size,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: RADIUS_CONTROL,
        backgroundColor: colors().background,
        borderWidth: 1,
        borderColor: colors().border,
        overflow: "hidden",
      }}
    >
      <If
        when={props.src}
        else={
          <View
            testID={props.placeholderTestID}
            style={{
              width: size,
              height: size,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: RADIUS_CONTROL,
              backgroundColor: colors().background,
              borderWidth: 1,
              borderColor: colors().border,
            }}
          >
            <Icon markup={props.placeholder} color={colors().foreground} size={iconSize} />
          </View>
        }
      >
        {(src) => (
          <Image
            src={src()}
            testID={props.imageTestID}
            style={{
              width: size,
              height: size,
              borderRadius: RADIUS_CONTROL,
            }}
          />
        )}
      </If>
    </View>
  );
}
