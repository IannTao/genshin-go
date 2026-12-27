import { Image, View } from "nsh";
import { ICON_USER } from "../icons";
import { Icon, ICON_MEDIUM, ICON_SMALL } from "./Icon";
import { RADIUS_CAPSULE } from "../spacing";
import { p } from "../tokens";

/** Circular shared avatar primitive (the only place besides pills a capsule radius is allowed). */
export function Avatar(props: {
  size?: number;
  src?: string | null;
  testID?: string;
  accessibilityLabel?: string;
  selected?: boolean;
  background?: string;
}) {
  const size = props.size ?? 32;
  return (
    <View
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel ?? "账号头像"}
      style={{
        width: size,
        height: size,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        overflow: "hidden",
        borderRadius: RADIUS_CAPSULE,
        backgroundColor: props.background ?? p().control,
        borderWidth: props.selected ? 2 : 1,
        borderColor: props.selected ? p().accent : p().border,
      }}
    >
      {props.src ? (
        <Image
          src={props.src}
          style={{ width: size, height: size, objectFit: "cover" }}
        />
      ) : (
        <Icon
          markup={ICON_USER}
          color={p().mutedInk}
          size={size >= 32 ? ICON_MEDIUM : ICON_SMALL}
        />
      )}
    </View>
  );
}
