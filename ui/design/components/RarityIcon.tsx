import { Image, View } from "nsh";
import { RADIUS_CAPSULE, RADIUS_CONTROL } from "../spacing";
import { abilityIconColors, normalizeRarity, p, rarityIconColors } from "../tokens";
import { Icon, ICON_LARGE, ICON_MEDIUM, ICON_SMALL } from "./Icon";

export const RARITY_ICON_SMALL = 20;
export const RARITY_ICON_MEDIUM = 40;
export const RARITY_ICON_LARGE = 56;
export const RARITY_ICON_HERO = 72;

export interface RarityIconProps {
  rarity?: number | null;
  size?: number;
  width?: number;
  height?: number;
  src?: string | null;
  placeholder: string;
  testID?: string;
  imageTestID?: string;
  placeholderTestID?: string;
  accessibilityLabel?: string;
  circle?: boolean;
  /** High-contrast badge for transparent white-line official ability icons. */
  ability?: boolean;
}

/** Flat square icon slot tinted by the entry's 1–5 star rarity tokens. */
export function RarityIcon(props: RarityIconProps) {
  const size = props.size ?? RARITY_ICON_MEDIUM;
  const width = props.width ?? size;
  const height = props.height ?? size;
  const iconSize = Math.min(width, height) >= 48 ? ICON_LARGE : Math.min(width, height) >= 32 ? ICON_MEDIUM : ICON_SMALL;
  const radius = () => (props.circle ? RADIUS_CAPSULE : RADIUS_CONTROL);
  const colors = () =>
    props.ability ? abilityIconColors(p()) : rarityIconColors(p(), props.rarity);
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
        width,
        height,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: radius(),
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
              width,
              height,
              alignItems: "center",
              justifyContent: "center",
              borderRadius: radius(),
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
              width,
              height,
              borderRadius: radius(),
            }}
          />
        )}
      </If>
    </View>
  );
}
