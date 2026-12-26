import { PillBadge, type BadgeTone } from "./PillBadge";

export type StatusChipStatus = "done" | "pending" | "warning" | "danger" | "neutral";

function toneFor(status: StatusChipStatus): BadgeTone {
  switch (status) {
    case "done":
      return "positive";
    case "pending":
      return "pending";
    case "warning":
      return "warning";
    case "danger":
      return "danger";
    default:
      return "neutral";
  }
}

/**
 * Semantic status chip for done/pending/warning/danger states. Done keeps the
 * neutral CARD surface with only the green check icon, pending exposes the
 * dashed ring, and warning/danger keep restrained semantic surfaces.
 */
export function StatusChip(props: {
  label: string;
  status?: StatusChipStatus;
  icon?: string;
  testID?: string;
  textTestID?: string;
}) {
  return (
    <PillBadge
      label={props.label}
      tone={toneFor(props.status ?? "neutral")}
      icon={props.icon}
      testID={props.testID}
      textTestID={props.textTestID}
    />
  );
}
