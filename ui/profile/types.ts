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

export interface PlannerNotice {
  tone: string;
  message: string;
}

export interface PlannerOption {
  value: string;
  label: string;
}

export interface PlannerMainStatSlotOption {
  slot: string;
  slotLabel: string;
  options: PlannerOption[];
}

export interface PlannerMeta {
  setOptions: PlannerOption[];
  mainStatOptions: PlannerMainStatSlotOption[];
  substatOptions: PlannerOption[];
  equipmentOptions: PlannerOption[];
  allocationOptions: PlannerOption[];
  objectiveOptions: PlannerOption[];
}

export interface PlannerRosterCandidate {
  identity: string;
  testId: string;
  key: string;
  name: string;
  icon: IconRef | null;
}

export interface PlannerMainWeight {
  slot: string;
  stat: string;
  weight: number;
}

export interface PlannerSubstatWeight {
  key: string;
  label: string;
  weight: number;
}

export type PlannerSetKind = "any" | "fourPiece" | "twoPlusTwo";

export interface PlannerTarget {
  targetId: string;
  testId: string;
  characterKey: string;
  characterName: string;
  purpose: string;
  purposeLabel: string;
  priority: number;
  enabled: boolean;
  setKind: PlannerSetKind;
  setPrimary: string | null;
  setSecondary: string | null;
  setLabel: string;
  mainStatWeights: PlannerMainWeight[];
  substatWeights: PlannerSubstatWeight[];
  critRateCap: number | null;
  energyRechargeMin: number | null;
}

export interface PlannerScenario {
  scenarioId: string;
  testId: string;
  name: string;
  equipment: string;
  equipmentLabel: string;
  allocation: string;
  allocationLabel: string;
}

export interface PlannerSlotResult {
  slot: string;
  label: string;
  hasArtifact: boolean;
  setName: string | null;
  mainStatLabel: string | null;
  rarity: number | null;
  level: number | null;
  normalizedScore: number;
  weightedRolls: number;
  gapToTarget: number;
  weak: boolean;
  borrowedFrom: string | null;
  borrowedFromName: string | null;
  borrowedLabel: string | null;
}

export interface PlannerCharacterResult {
  targetId: string;
  testId: string;
  characterName: string;
  purpose: string;
  purposeLabel: string;
  priority: number;
  status: "solved" | "infeasible" | "cancelled";
  statusText: string;
  overallCompletion: number;
  overallWeightedRolls: number;
  baselineNormalizedScore: number;
  baselineWeightedRolls: number;
  deltaNormalizedScore: number;
  deltaWeightedRolls: number;
  overallGapToTarget: number;
  weakestSlot: string | null;
  weakSlots: string[];
  weakSlotLabels: string[];
  borrowedOwners: string[];
  conflictLines: string[];
  slots: PlannerSlotResult[];
  saveName: string;
  canSave: boolean;
}

export interface PlannerSlotCompletion {
  slot: string;
  label: string;
  averageScore: number;
  progress: number;
  weakCount: number;
  weak: boolean;
}

export interface PlannerConflict {
  firstTargetId: string;
  secondTargetId: string;
  text: string;
}

export interface PlannerResultPolicy {
  equipment: string;
  equipmentLabel: string;
  allocation: string;
  allocationLabel: string;
}

export interface PlannerResult {
  cancelled: boolean;
  baselineScore: number;
  totalWeightedRolls: number;
  nodesExplored: number;
  combinationsEvaluated: number;
  policy: PlannerResultPolicy;
  objective: string;
  objectiveLabel: string;
  slotCompletion: PlannerSlotCompletion[];
  infeasibleSummary: string | null;
  conflicts: PlannerConflict[];
  characters: PlannerCharacterResult[];
}

export interface PlannerSaveConfirm {
  title: string;
  description: string;
  confirmLabel: string;
  lines: string[];
  testId: string;
  cancelTestId: string;
  confirmTestId: string;
}

export interface PlannerResourceCost {
  slot: string;
  label: string;
  cost: number;
}

export interface PlannerResourceSlotCosts {
  elixir: PlannerResourceCost[];
  dust: PlannerResourceCost[];
}

export interface PlannerResourceElixirRow {
  testId: string;
  slot: string;
  slotLabel: string;
  cost: number;
  affordable: boolean;
  hasRecommendation: boolean;
  setLabel: string | null;
  mainStatLabel: string | null;
  substatsLabel: string | null;
  expectedGain: number;
  improvementProbability: number;
  gainPerCost: number;
}

export interface PlannerResourceDustRow {
  testId: string;
  artifactId: string;
  setLabel: string;
  slot: string;
  slotLabel: string;
  mainStatLabel: string;
  sourceSubstatsLabel: string;
  lockedSubstatsLabel: string;
  initialFour: boolean;
  initialLabel: string;
  enhancementRolls: number;
  dustCost: number;
  affordable: boolean;
  enlightenmentPreview: string;
  expectedGain: number;
  improvementProbability: number;
  gainPerCost: number;
}

export interface PlannerResourceReport {
  targetId: string;
  onlyInitialFour: boolean;
  baselineScore: number;
  elixir: {
    baselineScore: number;
    rows: PlannerResourceElixirRow[];
  };
  dust: {
    baselineScore: number;
    total: number;
    evaluatedArtifacts: number;
    rows: PlannerResourceDustRow[];
  };
}

export interface PlannerFarmNatural {
  expectedGain: number;
  improvementProbability: number;
  meanScore: number;
}

export interface PlannerFarmSlotDiagnostic {
  slot: string;
  label: string;
  expectedGain: number;
  improvementProbability: number;
}

export interface PlannerFarmComparison {
  resource: "elixir" | "dust";
  resourceLabel: string;
  cost: number;
  slot: string;
  slotLabel: string;
  lockedSubstatsLabel: string;
  artifactId: string | null;
  immediateExpectedGain: number;
  immediateProbability: number;
  afterExpectedGain: number;
  afterProbability: number;
  combinedExpectedGain: number;
}

export interface PlannerFarmResult {
  cancelled: boolean;
  days: number;
  dailyResin: number;
  resinPerRun: number;
  runs: number;
  seed: number;
  trials: number;
  expectedDropsPerTrial: number;
  meanDropsPerTrial: number;
  initialFourRatio: number;
  baselineScore: number;
  natural: PlannerFarmNatural;
  slotDiagnostics: PlannerFarmSlotDiagnostic[];
  comparisons: PlannerFarmComparison[];
}

export interface PlannerResourceLongRun {
  running: boolean;
  progress: number;
  result: PlannerFarmResult | null;
  error: string | null;
}

export interface PlannerResourceSnapshot {
  targetId: string | null;
  onlyInitialFour: boolean;
  elixirBudget: number;
  dustBudget: number;
  elixirBudgetSource: "manual" | "inventory" | "missing";
  dustBudgetSource: "manual" | "inventory" | "missing";
  elixirInventoryQuantity: number | null;
  dustInventoryQuantity: number | null;
  progress: number;
  stage: number;
  nextGuarantee: number;
  days: number;
  dailyResin: number;
  resinPerRun: number;
  slotCosts: PlannerResourceSlotCosts;
  report: PlannerResourceReport | null;
  longRun: PlannerResourceLongRun;
  error: string | null;
}

export interface PlannerSnapshot {
  state: "noUid" | "noSnapshot" | "ready" | "error";
  uid: string | null;
  hasSnapshot: boolean;
  hasRoster: boolean;
  capturedText: string | null;
  roster: PlannerRosterCandidate[];
  targets: PlannerTarget[];
  scenarios: PlannerScenario[];
  meta: PlannerMeta;
  result: PlannerResult | null;
  resource: PlannerResourceSnapshot;
  error: string | null;
  notice: PlannerNotice | null;
  saveConfirm: PlannerSaveConfirm | null;
}

export function emptyPlannerResourceSnapshot(): PlannerResourceSnapshot {
  return {
    targetId: null,
    onlyInitialFour: false,
    elixirBudget: 0,
    dustBudget: 0,
    elixirBudgetSource: "missing",
    dustBudgetSource: "missing",
    elixirInventoryQuantity: null,
    dustInventoryQuantity: null,
    progress: 0,
    stage: 0,
    nextGuarantee: 3,
    days: 30,
    dailyResin: 180,
    resinPerRun: 20,
    slotCosts: { elixir: [], dust: [] },
    report: null,
    longRun: { running: false, progress: 0, result: null, error: null },
    error: null,
  };
}

export function emptyPlannerSnapshot(): PlannerSnapshot {
  return {
    state: "noUid",
    uid: null,
    hasSnapshot: false,
    hasRoster: false,
    capturedText: null,
    roster: [],
    targets: [],
    scenarios: [],
    meta: {
      setOptions: [],
      mainStatOptions: [],
      substatOptions: [],
      equipmentOptions: [],
      allocationOptions: [],
      objectiveOptions: [],
    },
    result: null,
    resource: emptyPlannerResourceSnapshot(),
    error: null,
    notice: null,
    saveConfirm: null,
  };
}

export interface ProfileSnapshot {
  loadError: string | null;
  activeUid: string | null;
  roleData: ProfileRoleData;
  roster: RosterSnapshot;
  detail: CharacterDetail | null;
  planner: PlannerSnapshot;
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
    planner: emptyPlannerSnapshot(),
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
