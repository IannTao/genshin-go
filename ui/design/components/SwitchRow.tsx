import { Text, View } from "nsh";
import { ToggleSwitch } from "./ToggleSwitch";
import { SPACE_1, SPACE_3 } from "../spacing";
import { p } from "../tokens";
import { CONTROL } from "../typography";

/**
 * Switch row with a visible label, compact 36x20 or regular 48x24 track and themed thumb.
 * Deliberately has no description slot: labels and live state must be self-explanatory.
 */
export function SwitchRow(props: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  compact?: boolean;
  testID?: string;
}) {
  return (
    <View style={{ gap: SPACE_1, minWidth: 0 }}>
      <View
        style={{
          flexDirection: "row",
          flexWrap: "wrap",
          alignItems: "center",
          gap: SPACE_3,
          minWidth: 0,
        }}
      >
        <Text style={{ fontSize: CONTROL, color: p().ink }}>{props.label}</Text>
        <ToggleSwitch
          testID={props.testID}
          label={props.label}
          checked={props.checked}
          onChange={props.onChange}
          disabled={props.disabled}
          compact={props.compact}
        />
      </View>
    </View>
  );
}
