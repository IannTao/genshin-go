import { Image } from "nsh";
import { iconUri } from "../icons";

export const ICON_SMALL = 16;
export const ICON_MEDIUM = 20;
export const ICON_LARGE = 24;

/** Tinted stroked SVG icon rendered from the shared 24x24 set. */
export function Icon(props: { markup: string; color: string; size?: number }) {
  return (
    <Image
      src={iconUri(props.markup)}
      style={{
        width: props.size ?? ICON_MEDIUM,
        height: props.size ?? ICON_MEDIUM,
        tintColor: props.color,
      }}
    />
  );
}
