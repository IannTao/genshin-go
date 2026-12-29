//! Shared desktop design-system primitives aligned with DESIGN.md.
//!
//! This barrel keeps the `./components` import contract stable; each primitive
//! lives in its own file under `./components/` and composes unstyled `nsh/base`
//! behavior with the single semantic palette in `./tokens`.

export { ICON_LARGE, ICON_MEDIUM, ICON_SMALL, Icon } from "./components/Icon";
export { Button } from "./components/Button";
export { IconButton } from "./components/IconButton";
export { CountBadge } from "./components/CountBadge";
export { DragHandle } from "./components/DragHandle";
export { Card } from "./components/Card";
export { Avatar } from "./components/Avatar";
export { CardHeading } from "./components/CardHeading";
export { BodyText } from "./components/BodyText";
export { StatusDot } from "./components/StatusDot";
export { StatusStrip } from "./components/StatusStrip";
export { PillBadge } from "./components/PillBadge";
export type { BadgeTone } from "./components/PillBadge";
export { StatusChip } from "./components/StatusChip";
export type { StatusChipStatus } from "./components/StatusChip";
export { SignInStatusCell } from "./components/SignInStatusCell";
export type { SignInStatusCellState } from "./components/SignInStatusCell";
export { StepIndicator } from "./components/StepIndicator";
export type { StepIndicatorStep, StepIndicatorVariant } from "./components/StepIndicator";
export { Checkbox } from "./components/Checkbox";
export { RarityBadge } from "./components/RarityBadge";
export { LoadingNote } from "./components/LoadingNote";
export {
  RARITY_ICON_HERO,
  RARITY_ICON_LARGE,
  RARITY_ICON_MEDIUM,
  RARITY_ICON_SMALL,
  RarityIcon,
} from "./components/RarityIcon";
export type { RarityIconProps } from "./components/RarityIcon";
export { AlertBanner } from "./components/AlertBanner";
export { ToastStack, pushToast, dismissToast, clearToasts, currentToasts } from "./components/Toast";
export type { ToastItem, ToastOptions } from "./components/Toast";
export { Popover } from "./components/Popover";
export { HintTooltip } from "./components/Tooltip";
export { NoticeBanner } from "./components/NoticeBanner";
export type { NoticeValue } from "./components/NoticeBanner";
export { ProgressBar } from "./components/ProgressBar";
export { DisclosureSection } from "./components/DisclosureSection";
export { FilterChip } from "./components/FilterChip";
export type { FilterChipVariant } from "./components/FilterChip";
export { SelectableButton } from "./components/SelectableButton";
export { QuietLink } from "./components/QuietLink";
export { SegmentedControl } from "./components/SegmentedControl";
export { ToggleSwitch } from "./components/ToggleSwitch";
export { SwitchRow } from "./components/SwitchRow";
export { Pagination, pageWindow } from "./components/Pagination";
export { PageHeader } from "./components/PageHeader";
export { PageToolbar } from "./components/PageToolbar";
export { ToolbarCard, FilterBar, ToolbarGroup } from "./components/ToolbarCard";
export type { ToolbarCardVariant } from "./components/ToolbarCard";
export { PageTabs } from "./components/PageTabs";
export { SelectControl } from "./components/SelectControl";
export { Hairline } from "./components/Hairline";
export { FormRow } from "./components/FormRow";
export { PropertyRow } from "./components/PropertyRow";
export { CompactField } from "./components/CompactField";
export { InlineField } from "./components/InlineField";
export { TextInput } from "./components/TextInput";
export { SubtleCell } from "./components/SubtleCell";
export { DataTable, DATATABLE_HEADER_HEIGHT, DATATABLE_ROW_HEIGHT } from "./components/DataTable";
export type { DataTableColumn, DataTableSort } from "./components/DataTable";
export { focusRing } from "./components/internal";
export { ModalDialog } from "./components/ModalDialog";
export { EmptyState } from "./components/EmptyState";
export { ConfirmDialog } from "./components/ConfirmDialog";
export { ContentDialog } from "./components/ContentDialog";
