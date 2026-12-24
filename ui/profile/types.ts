//! Typed projections crossed between the Rust profile bridge and TSX.

import type { EncyclopediaCategoryKey } from "../encyclopedia/types";

export interface ProfileNotice {
  tone: string;
  message: string;
}

export interface ProfileStatus {
  known: boolean;
  source: string;
  display: string | null;
  relative: string | null;
  stale: boolean;
  staleLabel: string | null;
}

export type IconRef =
  | {
      kind: "character";
      key: string;
      configId?: string | null;
      rarity?: number | null;
    }
  | { kind: "artifact"; setKey: string; slot: string; rarity: number };

export interface RosterCard {
  identity: string;
  key: string;
  elementKey: string;
  testIdOpen: string;
  testIdIcon: string;
  name: string;
  elementBadge: string | null;
  levelLine: string;
  talentLine: string;
  icon: IconRef | null;
}

export interface RosterSnapshot {
  state: "noUid" | "empty" | "error" | "list";
  error?: string | null;
  status?: ProfileStatus | null;
  cards: RosterCard[];
}

export interface ProfileRoleData {
  roster: number;
  growth: number;
  inventory: number;
}

export interface ArtifactSlotRow {
  slotKey: string;
  testId: string;
  content: string;
  hasArtifact: boolean;
  icon: IconRef | null;
  iconTestId: string | null;
}

export interface RefreshedArtifact {
  slotKey: string;
  testId: string;
  content: string;
}

export interface ArtifactsSnapshot {
  error: string | null;
  hasSnapshot: boolean;
  capturedText: string | null;
  stale: boolean;
  staleLabel: string | null;
  emptyText: string;
  slots: ArtifactSlotRow[];
  refreshed: { title: string; slots: RefreshedArtifact[] } | null;
}

export interface PresetResultSlot {
  slotKey: string;
  testId: string;
  text: string;
}

export interface PresetResult {
  line: string;
  testId: string;
  slots: PresetResultSlot[];
  affected: { testId: string; text: string } | null;
  conflicts: { testId: string; text: string } | null;
}

export interface PresetTarget {
  identity: string;
  testId: string;
  label: string;
  selected: boolean;
}

export interface PresetWearPicker {
  testId: string;
  titleTestId: string;
  title: string;
  targets: PresetTarget[];
  valid: boolean;
  invalidTestId: string;
  invalidText: string;
  confirmTestId: string;
  confirmLabel: string;
  cancelTestId: string;
  cancelLabel: string;
}

export interface SceneChip {
  sceneId: string;
  label: string;
  testId: string;
}

export interface TeamCandidate {
  identity: string;
  selected: boolean;
  label: string;
  testId: string;
}

export interface AutomationPanel {
  testId: string;
  scene: {
    title: string;
    currentSceneId: number | null;
    addCurrentLabel: string;
    addCurrentTestId: string;
    currentEmptyText: string;
    currentEmptyTestId: string;
    inputTestId: string;
    inputLabel: string;
    inputPlaceholder: string;
    addLabel: string;
    addTestId: string;
    chips: SceneChip[];
  };
  team: {
    title: string;
    description: string;
    candidates: TeamCandidate[];
    emptyText: string;
    hasMembers: boolean;
    clearLabel: string;
    clearTestId: string;
  };
}

export interface PresetAutomation {
  statusText: string;
  statusTestId: string;
  enabled: boolean;
  toggleTestId: string;
  toggleDisabled: boolean;
  scenesText: string;
  scenesTestId: string;
  teamText: string;
  teamTestId: string;
  configLabel: string;
  configTestId: string;
  configOpen: boolean;
  panel: AutomationPanel | null;
}

export interface PresetCard {
  index: number;
  id: number;
  testId: string;
  name: string;
  nameTestId: string;
  slots: string;
  slotsTestId: string;
  automation: PresetAutomation;
  result: PresetResult | null;
  gateEnabled: boolean;
  wearTestId: string;
  wearLabel: string;
  wearDisabledTestId: string;
  wearDisabledText: string;
  wearPicker: PresetWearPicker | null;
  canEdit: boolean;
  editTestId: string;
  editLabel: string;
  deleteTestId: string;
  deleteLabel: string;
}

export interface PickerFilter {
  setKey: string | null;
  label: string;
  active: boolean;
  testId: string;
}

export interface PickerArtifact {
  index: number;
  containerTestId: string;
  summaryTestId: string;
  summary: string;
  icon: IconRef | null;
  selectTestId: string;
  selectLabel: string;
  selected: boolean;
}

export interface PresetPicker {
  testId: string;
  titleTestId: string;
  title: string;
  filters: PickerFilter[];
  sortTestId: string;
  sortLabel: string;
  closeTestId: string;
  closeLabel: string;
  listTestId: string;
  listText: string;
  artifacts: PickerArtifact[];
}

export interface EditorSlot {
  slotKey: string;
  label: string;
  testId: string;
  summaryTestId: string;
  summary: string;
  selectedTestId: string;
  selected: string;
  icon: IconRef | null;
  warehouseTestId: string;
  warehouseLabel: string;
  currentTestId: string;
  currentLabel: string;
  clearTestId: string;
  clearLabel: string;
}

export interface PresetEditor {
  title: string;
  nameLabel: string;
  namePlaceholder: string;
  nameTestId: string;
  name: string;
  slots: EditorSlot[];
  saveTestId: string;
  saveLabel: string;
  cancelTestId: string;
  cancelLabel: string;
  picker: PresetPicker | null;
}

export interface ConfirmDelete {
  presetId: number;
  title: string;
  description: string;
  cancelLabel: string;
  confirmLabel: string;
  dialogTestId: string;
  cancelTestId: string;
  confirmTestId: string;
}

export interface PresetsSnapshot {
  writable: boolean;
  warehouseError: ProfileNotice | null;
  readonlyText: string | null;
  createLabel: string;
  disabledLabel: string;
  error: ProfileNotice | null;
  notice: ProfileNotice | null;
  empty: boolean;
  emptyTitle: string;
  emptyDescription: string;
  cards: PresetCard[];
  editor: PresetEditor | null;
  confirmDelete: ConfirmDelete | null;
  listError: string | null;
}

export interface LibraryLink {
  category: EncyclopediaCategoryKey;
  slug: string;
  name: string;
  label: string;
  testId: string;
}

export interface CharacterDetail {
  identity: string;
  uid: string;
  name: string;
  title: string;
  muted: string;
  elementLine: string;
  levelLine: string;
  constellationLine: string;
  talentsLine: string;
  status: ProfileStatus;
  icon: IconRef | null;
  libraryLink: LibraryLink | null;
  proxy: {
    statusLine: string;
    detailLine: string;
    readOnlyHint: string | null;
  };
  artifacts: ArtifactsSnapshot;
  presets: PresetsSnapshot;
}

export interface ProfileSnapshot {
  loadError: string | null;
  activeUid: string | null;
  roleData: ProfileRoleData;
  roster: RosterSnapshot;
  detail: CharacterDetail | null;
}

export interface ProfileSubscription {
  token: number;
  snapshot: ProfileSnapshot;
}

export function emptyProfileSnapshot(): ProfileSnapshot {
  return {
    loadError: null,
    activeUid: null,
    roleData: { roster: 0, growth: 0, inventory: 0 },
    roster: { state: "noUid", cards: [] },
    detail: null,
  };
}

export type GrowthKind = "character" | "weapon";

export interface GrowthPlanSummary {
  key: string;
  name: string;
  currentLevel: number;
  targetLevel: number;
  label: string;
  testId: string;
}

export interface GrowthPlansResponse {
  ok: boolean;
  error?: string;
  kind?: GrowthKind;
  subject?: string;
  prefix?: string;
  uid?: string | null;
  pageSize?: number;
  items: GrowthPlanSummary[];
  total: number;
}

export interface GrowthSearchItem {
  key: string;
  name: string;
  label: string;
}

export interface GrowthSearchResponse {
  ok: boolean;
  error?: string;
  subject?: string;
  prefix?: string;
  query?: string;
  page?: number;
  pageCount?: number;
  total?: number;
  items: GrowthSearchItem[];
}

export interface GrowthEditorResponse {
  ok: boolean;
  error?: string;
  kind?: GrowthKind;
  key?: string;
  name?: string;
  description?: string;
  current: string[];
  target: string[];
  fieldKeys: string[];
  fieldLabels: string[];
}

export interface MaterialLink {
  category: EncyclopediaCategoryKey;
  slug: string;
  name: string;
  linkLabel: string;
  testId: string;
}

export interface MaterialRow {
  id: number;
  testId: string;
  line: string;
  link: MaterialLink | null;
}

export interface GrowthStock {
  state: "available" | "empty" | "error";
  sourceLabel: string;
  sourceValue: string;
  capturedLabel?: string;
  capturedValue?: string;
  stale?: boolean;
  staleLabel?: string;
  emptyTitle?: string;
  emptyHint?: string;
  actionLabel?: string;
  error?: string;
}

export interface GrowthExperienceRow {
  id: number;
  testId: string;
  line: string;
  link: MaterialLink | null;
}

export interface GrowthExperience {
  properties: { label: string; value: string }[];
  instruction: string;
  rows: GrowthExperienceRow[];
}

export interface GrowthPreviewResponse {
  ok: boolean;
  error?: string | null;
  stock?: GrowthStock;
  materials?: MaterialRow[];
  noMaterials?: boolean;
  experience?: GrowthExperience | null;
}

export interface GrowthSaveResponse {
  ok: boolean;
  notice: ProfileNotice;
}
