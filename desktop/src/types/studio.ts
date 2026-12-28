export type StudioTheme =
  | "obsidian"
  | "deep-space"
  | "emerald"
  | "midnight"
  | "amber"
  | "nord"
  | "arctic"
  | "paper"
  | "aqua-light";

export interface ThemePresetMeta {
  id: StudioTheme;
  label: string;
  desc: string;
  kind: "dark" | "light";
  swatchBg: string;
  swatchAccent: string;
}

export const THEME_PRESETS: ThemePresetMeta[] = [
  { id: "obsidian", label: "曜石深空 (Obsidian)", desc: "纯正炭灰底 · 钴蓝强调", kind: "dark", swatchBg: "#0F1115", swatchAccent: "#3B82F6" },
  { id: "deep-space", label: "深空蓝 (Deep Space)", desc: "冷调深蓝底 · 天蓝强调", kind: "dark", swatchBg: "#06090F", swatchAccent: "#38BDF8" },
  { id: "emerald", label: "翡翠极光 (Emerald)", desc: "纯正炭灰底 · 翠绿点缀", kind: "dark", swatchBg: "#0F1115", swatchAccent: "#10B981" },
  { id: "midnight", label: "午夜紫 (Midnight)", desc: "纯正炭灰底 · 紫罗兰强调", kind: "dark", swatchBg: "#0F1115", swatchAccent: "#8B5CF6" },
  { id: "amber", label: "日暮琥珀 (Amber)", desc: "纯正炭灰底 · 暖橙强调", kind: "dark", swatchBg: "#0F1115", swatchAccent: "#F59E0B" },
  { id: "nord", label: "北欧冰川 (Nord)", desc: "柔和岩蓝灰 · 冰青强调", kind: "dark", swatchBg: "#2E3440", swatchAccent: "#88C0D0" },
  { id: "arctic", label: "科研纯白 (Arctic)", desc: "投影首选 · 纯白钴蓝", kind: "light", swatchBg: "#F4F6F9", swatchAccent: "#2563EB" },
  { id: "paper", label: "暖纸护眼 (Paper)", desc: "米白纸感 · 适合久读", kind: "light", swatchBg: "#F7F3EB", swatchAccent: "#B45309" },
  { id: "aqua-light", label: "清朗青白 (Aqua)", desc: "淡青白底 · 清晰清爽", kind: "light", swatchBg: "#F0F7F9", swatchAccent: "#0284C7" },
];

export function isLightTheme(theme: StudioTheme): boolean {
  return theme === "arctic" || theme === "paper" || theme === "aqua-light";
}

export interface FontPresetMeta {
  id: string;
  label: string;
  stack: string;
}

export const FONT_PRESETS: FontPresetMeta[] = [
  { id: "arial-yahei", label: "Arial + 微软雅黑（默认）", stack: 'Arial, "Microsoft YaHei", "Microsoft YaHei UI", "PingFang SC", sans-serif' },
  { id: "system", label: "系统默认无衬线", stack: 'system-ui, -apple-system, "Segoe UI", "Microsoft YaHei", "PingFang SC", sans-serif' },
  { id: "yahei", label: "微软雅黑 / 苹方", stack: '"Microsoft YaHei", "PingFang SC", "Hiragino Sans GB", sans-serif' },
  { id: "kaiti", label: "楷体 (KaiTi)", stack: '"KaiTi", "STKaiti", "Kaiti SC", serif' },
  { id: "songti", label: "宋体 (SimSun)", stack: '"SimSun", "STSong", "Songti SC", serif' },
  { id: "times", label: "Times New Roman", stack: '"Times New Roman", "SimSun", Georgia, serif' },
  { id: "georgia", label: "Georgia", stack: 'Georgia, "Noto Serif CJK SC", "SimSun", serif' },
  { id: "mono", label: "等宽编程字体", stack: '"Cascadia Code", "JetBrains Mono", Consolas, "Microsoft YaHei", monospace' },
];
export type NavRoute =
  | "overview"
  | "library"
  | "editor"
  | "analysis"
  | "hub"
  | "jobs"
  | "reports"
  | "settings";

export type RepresentationMode = "ball_stick" | "cpk" | "stick" | "licorice" | "wireframe";
export type ViewLayoutMode = "split" | "3d" | "2d";
export type EditTool =
  | "select"
  | "marquee"
  | "lasso"
  | "atom"
  | "bond"
  | "wedge"
  | "dash"
  | "wavy"
  | "dative"
  | "chain"
  | "ring"
  | "bracket"
  | "arrow"
  | "text"
  | "erase"
  | "fragment";

export type BondStereo = "none" | "wedge" | "dash" | "wavy" | "dative" | "bold" | "either";

export type StylePreset2D = "osc_bold" | "acs1996" | "rsc" | "wiley" | "angew";

export interface Style2DMetrics {
  bond_length_pt: number;
  line_width_pt: number;
  bold_width_pt: number;
  hash_spacing_pt: number;
  margin_width_pt: number;
  bond_spacing_pct: number;
  font_family: string;
  font_size_pt: number;
  aromatic_circle: boolean;
}

export type CanvasAnnotation =
  | {
      kind: "arrow";
      id: number;
      start: [number, number];
      end: [number, number];
      style: "single" | "reversible" | "resonance" | "retro";
      label_top?: string | null;
      label_bottom?: string | null;
    }
  | {
      kind: "bracket";
      id: number;
      min: [number, number];
      max: [number, number];
      subscript: string;
      shape: "square" | "round" | "curly";
    }
  | {
      kind: "text";
      id: number;
      pos: [number, number];
      text: string;
      font_size: number;
      bold: boolean;
    };

export interface LintIssue {
  code: string;
  severity: "error" | "warning" | "info" | string;
  category: string;
  message: string;
  atoms: number[];
  bonds?: number[];
  point_2d?: [number, number] | null;
  fix_action?: string | null;
}

export interface LintReport {
  ok: boolean;
  error_count: number;
  warning_count: number;
  clash_count: number;
  median_bond_len: number;
  ring_atom_count: number;
  issues: LintIssue[];
}

export interface ScaffoldEntry {
  name: string;
  role: string;
  family: string;
  smiles: string;
  formula: string;
  mol_weight: number;
  num_rings: number;
  inchikey: string;
  model_type: string;
  source: string;
}

export interface CopolymerPlan {
  ratio_a: number;
  ratio_b: number;
  total_units: number;
  ratio_label: string;
  sequence: string[];
}

export interface ConservationReport {
  ok: boolean;
  expected_mw: number;
  actual_mw: number;
  mw_diff: number;
  expected_counts: Record<string, number>;
  actual_counts: Record<string, number>;
  mismatches: string[];
}

export interface MonomerSlotSummary {
  name: string;
  formula: string;
  molecular_weight: number;
  num_atoms: number;
  num_bonds: number;
}

export interface XlsxExportStats {
  rows: number;
  total_image_refs: number;
  unique_media_files: number;
  zip_bytes: number;
}

export interface SsotExportResultItem {
  folder: string;
  files: string[];
  info: {
    name: string;
    role: string;
    formula: string;
    molecular_weight: number;
    num_atoms: number;
    num_bonds: number;
    lint_ok: boolean;
    clash_count: number;
    error_count: number;
    source_note: string;
  };
}

export interface ElementInfo {
  atomic_number: number;
  symbol: string;
  name: string;
  name_cn: string;
  atomic_weight: number;
  electronegativity: number | null;
  vdw_radius: number;
  covalent_radius: number;
  electron_config: string;
  group: number;
  period: number;
  block: string;
  category: string;
  hex_color: string;
  text_color: string;
}

export interface FragmentInfo {
  id: string;
  name_cn: string;
  name_en: string;
  formula: string;
  category: string;
  smiles: string;
  attachment_bond_order: number;
  num_atoms: number;
  description: string;
}

export interface RingTemplateSpec {
  id: string;
  label: string;
  size: number;
  aromatic: boolean;
  hetero?: Record<number, number>;
}

export interface PresetItem {
  id: string;
  name: string;
  label: string;
  category: string;
  smiles: string;
}

export interface Preview2DStructure {
  atoms: Array<{
    index: number;
    symbol: string;
    atomic_num: number;
    x2: number;
    y2: number;
    color: [number, number, number];
  }>;
  bonds: Array<{
    i: number;
    j: number;
    order: number;
    aromatic: boolean;
  }>;
}

export interface LibraryMoleculeEntry {
  id: string;
  name: string;
  label: string;
  category: string;
  smiles: string;
  formula: string;
  molecular_weight: number;
  num_atoms: number;
  num_bonds: number;
  multiplicity: number;
  preview_2d: Preview2DStructure;
  error?: string;
}

export interface UnitCellSummary {
  a: number;
  b: number;
  c: number;
  alpha: number;
  beta: number;
  gamma: number;
  space_group?: string;
}

export interface DocumentSummary {
  document_id?: string;
  name: string;
  formula: string;
  molecular_weight?: number | null;
  num_atoms: number;
  num_bonds: number;
  charge: number;
  multiplicity: number;
  spin_label: string;
  geometry_label: string;
  point_group: string;
  revision: number;
  can_undo: boolean;
  can_redo: boolean;
  has_2d: boolean;
  has_3d: boolean;
  source_path?: string | null;
  cell?: UnitCellSummary | null;
  box_origin?: [number, number, number] | null;
  presets: PresetItem[];
}

export interface BinaryMoleculeData {
  numAtoms: number;
  numBonds: number;
  revision: number;
  coords: Float32Array;
  atomicNumbers: Uint8Array;
  vdwRadii: Float32Array;
  atomRgba: Uint8Array;
  bondPairs: Uint32Array;
  bondOrders: Uint8Array;
  hasCell: boolean;
  boxOrigin?: Float32Array;
  cellMatrix?: Float32Array;
  center: [number, number, number];
  boundingRadius: number;
}

export interface Atom2DItem {
  index: number;
  atom_id: number;
  display_id: number;
  symbol: string;
  atomic_num: number;
  x2: number;
  y2: number;
  x: number;
  y: number;
  z: number;
  formal_charge: number;
  color: [number, number, number];
  attachment_point?: number | null;
  label_override?: string | null;
  lock_2d?: boolean;
}

export interface Bond2DItem {
  bond_id: number;
  i: number;
  j: number;
  order: number;
  aromatic: boolean;
  stereo?: BondStereo;
}

export interface Atoms2DPayload {
  truncated: boolean;
  num_atoms: number;
  atoms: Atom2DItem[];
  bonds: Bond2DItem[];
  annotations?: CanvasAnnotation[];
  style_2d?: StylePreset2D;
  style_metrics?: Style2DMetrics;
}

export interface TightBindingResult {
  molecule_name?: string;
  formula?: string;
  method?: string;
  homo_ev?: number;
  lumo_ev?: number;
  gap_ev?: number;
  mo_energies_ev?: number[];
  homo_index?: number;
  transitions?: Array<{
    wavelength_nm: number;
    oscillator_f: number;
    energy_ev?: number;
  }>;
  references?: Array<{
    name: string;
    homo_ev: number;
    lumo_ev: number;
    color: string;
  }>;
  skipped?: boolean;
  reason?: string;
  error?: string;
}

export interface QcParsedOrbitalResult {
  ok: boolean;
  source: string;
  kind: "fchk" | "log";
  method: string;
  alpha_electrons?: number;
  homo_index?: number;
  homo_ev: number;
  lumo_ev: number;
  gap_ev: number;
  mo_energies_ev: number[];
  window_start_index?: number;
}

export interface AnalysisCatalogItem {
  id: string;
  category: string;
  title: string;
  engine: string;
  state: string;
  note: string;
}

export interface AnalysisRunResult {
  analysis_id: string;
  title: string;
  status: string;
  summary: string;
  metrics: Record<string, unknown>;
  plot_x: number[];
  plot_y: number[];
  x_label: string;
  y_label: string;
}

export type JobStatus = "pending" | "running" | "completed" | "failed" | "cancelled";

export interface StudioJob {
  job_id: string;
  kind: string;
  name: string;
  document_name: string;
  input_revision: number;
  params: Record<string, unknown>;
  status: JobStatus;
  created_at: number;
  started_at: number | null;
  finished_at: number | null;
  logs: string[];
  result: unknown;
  error: string;
}

export interface LlmPreferences {
  base_url: string;
  model: string;
  temperature: number;
  max_tokens: number;
  reasoning_effort: string;
  has_api_key: boolean;
  masked_api_key: string;
}

export interface ExternalEngineStatus {
  id: string;
  name: string;
  available: boolean;
  executable_path: string | null;
  version_hint: string;
  sha256: string | null;
  diagnostic: string;
}

export interface CalChemRunResult {
  ok: boolean;
  mode: "sp" | "opt";
  method?: string;
  basis?: string;
  converged: boolean;
  total_energy_hartree?: number;
  energy_hartree?: number;
  electronic_energy_hartree?: number;
  nuclear_repulsion_hartree?: number;
  homo_ev?: number | null;
  lumo_ev?: number | null;
  gap_ev?: number | null;
  dipole_magnitude_debye?: number;
  n_ao?: number;
  steps?: number;
  error?: string;
}

export interface MultiwfnRunResult {
  ok: boolean;
  analysis_id: string;
  input_file: string;
  metrics: Record<string, unknown>;
  plot_x: number[];
  plot_y: number[];
  x_label: string;
  y_label: string;
  message: string;
  stdout_tail: string;
  error?: string;
}

export interface GromacsPipelineResult {
  ok: boolean;
  gmx_available: boolean;
  gmx_path: string | null;
  files: Record<string, string>;
}

export type A2UIBlock =
  | {
      type: "metrics_card";
      title: string;
      items: Array<{ label: string; value: string }>;
    }
  | {
      type: "orbital_card";
      title: string;
      homo_ev: number;
      lumo_ev: number;
      gap_ev: number;
      s1_text: string;
      pm6_match?: boolean;
    }
  | {
      type: "action_row";
      title: string;
      actions: Array<{ label: string; action: string }>;
    };

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  a2uiBlocks?: A2UIBlock[];
}

export interface RecentProjectEntry {
  name: string;
  path: string;
  formula?: string;
  numAtoms?: number;
  updatedAt: string;
}

export interface RecentAnalysisRecord {
  analysisId: string;
  title: string;
  moleculeName: string;
  status: string;
  timestamp: string;
}

export interface StudioNotification {
  id: string;
  level: "info" | "success" | "warning" | "error";
  title: string;
  detail?: string;
  timestamp: string;
}

export interface SystemTelemetry {
  appVersion: string;
  electronVersion: string;
  platform: string;
  arch: string;
  rssMb: number;
  sysFreeGb: number;
  sysTotalGb: number;
}

export interface PersistedStudioState {
  schemaVersion: number;
  theme: StudioTheme;
  reducedMotion: boolean;
  uiDensity: "compact" | "comfortable";
  navExpanded: boolean;
  layoutMode: ViewLayoutMode;
  inspectorWidth: number;
  splitRatio: number;
  autosaveEnabled: boolean;
  recentProjects: RecentProjectEntry[];
  recentAnalyses: RecentAnalysisRecord[];
  libraryCustomMolecules: LibraryMoleculeEntry[];
}

export interface MolForgeDesktopBridge {
  isElectron: boolean;
  windowControls: {
    minimize: () => Promise<void>;
    toggleMaximize: () => Promise<boolean>;
    close: () => Promise<void>;
    isMaximized: () => Promise<boolean>;
  };
  dialogs: {
    openStructureFile: () => Promise<{ cancelled: boolean; filePath?: string }>;
    openProjectFile: () => Promise<{ cancelled: boolean; filePath?: string }>;
    openQcLogFile: () => Promise<{ cancelled: boolean; filePath?: string }>;
    openExecutableFile: () => Promise<{ cancelled: boolean; filePath?: string }>;
    saveFile: (
      defaultName?: string,
      filters?: Array<{ name: string; extensions: string[] }>
    ) => Promise<{ cancelled: boolean; filePath?: string }>;
  };
  files: {
    writeTextAtomic: (targetPath: string, content: string) => Promise<{ ok: boolean; path: string }>;
    writeBase64Atomic: (targetPath: string, base64Data: string) => Promise<{ ok: boolean; path: string }>;
    readBase64: (targetPath: string) => Promise<{ ok: boolean; path: string; base64Data: string }>;
    readText: (targetPath: string) => Promise<{ ok: boolean; path: string; content: string }>;
  };
  workspace: {
    loadStudioState: () => Promise<PersistedStudioState>;
    saveStudioState: (patch: Partial<PersistedStudioState>) => Promise<PersistedStudioState>;
    saveAutosaveBase64: (base64Data: string, meta: Record<string, unknown>) => Promise<{ ok: boolean }>;
    loadAutosave: () => Promise<{
      available: boolean;
      meta?: { name?: string; formula?: string; savedAt?: string };
      base64Data?: string;
    }>;
    clearAutosave: () => Promise<{ ok: boolean }>;
  };
  system: {
    getTelemetry: () => Promise<SystemTelemetry>;
    openExternalHttps: (url: string) => Promise<{ ok: boolean }>;
    restartBridge: () => Promise<{ ok: boolean; detail: string; port?: number }>;
    getBridgeStatus?: () => Promise<{ connected: boolean; host: string; port: number }>;
  };
  api?: {
    request: (
      path: string,
      init?: { method?: string; body?: string; headers?: Record<string, string> }
    ) => Promise<{ ok: boolean; status: number; data: unknown }>;
    requestBinary: (path: string) => Promise<Uint8Array>;
  };
  onEvent: (channel: string, handler: (payload: unknown) => void) => () => void;
}

declare const __APP_VERSION__: string | undefined;
export const APP_VERSION = typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "0.10.0";

declare global {
  interface Window {
    molforgeDesktop?: MolForgeDesktopBridge;
  }
}

export type HubResourceKind = "plugin" | "skill" | "workflow" | "model";

export interface HubResource {
  id: string;
  kind: HubResourceKind;
  name: string;
  title: string;
  version: string;
  author: string;
  license: string;
  source: string;
  category: string;
  description: string;
  tags: string[];
  provides_capabilities: string[];
  requires_capabilities: string[];
  permissions: string[];
  sha256: string | null;
  installed: boolean;
  trusted: boolean;
  favorite: boolean;
  pinned: boolean;
  runnable: boolean;
  missing_dependencies: string[];
  status_reason: string;
  security_warnings: string[];
}

export interface CapabilitySpec {
  id: string;
  title: string;
  category: string;
  provider_plugin_id: string;
  adapter: string;
  permission: string;
  available: boolean;
  diagnostic: string;
}

export interface WorkflowNodeSpec {
  id: string;
  title: string;
  kind: string;
  capability: string | null;
  depends_on: string[];
  params: Record<string, unknown>;
}

export interface WorkflowSpec {
  schema_version: string;
  id: string;
  version: string;
  title: string;
  category: string;
  description: string;
  tags: string[];
  requires_capabilities: string[];
  permissions: string[];
  nodes: WorkflowNodeSpec[];
}

export interface WorkflowRun {
  run_id: string;
  workflow_id: string;
  title: string;
  status: "pending_approval" | "completed" | "failed" | "blocked";
  missing_dependencies: string[];
  requires_approval: boolean;
  node_records: Array<{
    node_id: string;
    title: string;
    capability: string | null;
    status: string;
    duration_ms: number;
    summary: string;
    output?: unknown;
  }>;
  outputs: Record<string, unknown>;
  provenance: {
    run_id: string;
    workflow_id: string;
    workflow_version: string;
    workflow_sha256: string;
    input_molecule_name: string;
    input_molecule_formula: string;
    input_molecule_sha256: string;
    matched_skill_ids: string[];
    capabilities_used: string[];
    approved_by_user: boolean;
    timestamp_unix: number;
  };
  error: string | null;
}

export type QcEngineExportId =
  | "calchem"
  | "gaussian"
  | "orca"
  | "rest"
  | "pyscf"
  | "xtb"
  | "qchem"
  | "cp2k"
  | "vasp";

export interface OpvSourceMeta {
  doi: string;
  title: string;
  extraction_method: string;
  confidence: number;
}

export interface OpvMoleculeSpec {
  name: string;
  role: string;
  smiles: string;
  repeat_unit_smiles?: string;
  polymer_class?: string;
  unit2_smiles?: string;
  unit1_mol_frac?: number;
  charge: number;
  multiplicity: number;
  geometry_xyz?: string;
}

export interface OpvDeviceMetrics {
  blend_partner?: string;
  pce_pct?: number;
  voc_v?: number;
  jsc_ma_cm2?: number;
  ff_pct?: number;
}

export interface OpvMoleculeV1 {
  schema: string;
  source: OpvSourceMeta;
  molecule: OpvMoleculeSpec;
  device_metrics: OpvDeviceMetrics;
}

export interface VisualVerifyReport {
  ok: boolean;
  backend_used: string;
  contract: OpvMoleculeV1;
  formula: string;
  molecular_weight: number;
  num_atoms: number;
  num_bonds: number;
  ring_atom_count: number;
  chemistry_validation: {
    valid: boolean;
    warnings?: string[];
  };
  lint_report: LintReport;
  guardrails?: Record<string, unknown> | null;
  preview_2d: Preview2DStructure;
  diagnostic: string;
}

export interface DimerBuildReport {
  donor_name: string;
  acceptor_name: string;
  donor_atoms: number;
  acceptor_atoms: number;
  plane_separation_ang: number;
  com_distance_ang: number;
  min_intermolecular_distance_ang: number;
  twist_deg: number;
}

export interface BlendBoxReport {
  box_length_ang: number;
  box_length_nm: number;
  target_density_g_cm3: number;
  effective_density_g_cm3: number;
  total_molecules: number;
  total_atoms: number;
  components: Array<{
    name: string;
    resname: string;
    count: number;
    atoms_per_molecule: number;
  }>;
}

export interface ProvenanceSha256Chain {
  smiles_or_2d_sha256: string;
  conformer_3d_xyz_sha256: string;
  forcefield_itp_sha256: string;
  mdp_sha256: string;
}

export interface DihedralTorsionFit {
  ai: number;
  aj: number;
  ak: number;
  al: number;
  rb_coeffs_kj_mol: [number, number, number, number, number, number];
  rmse_kj_mol?: number | null;
  source: string;
}

export interface OpvQcCouplingsV1 {
  schema: string;
  molecule_name: string;
  engine: string;
  engine_version: string;
  method: string;
  charge_model: string;
  atomic_charges: number[];
  dihedral_fits: DihedralTorsionFit[];
  total_energy_hartree?: number | null;
  homo_ev?: number | null;
  lumo_ev?: number | null;
  gap_ev?: number | null;
  dipole_debye?: number | null;
  lambda_hole_ev?: number | null;
  lambda_electron_ev?: number | null;
  v_hole_mev?: number | null;
  v_electron_mev?: number | null;
  fchk_path?: string | null;
  notes?: string | null;
}

export interface ExternalItpSummary {
  valid: boolean;
  moleculetype_name: string;
  atomtypes_count: number;
  atom_count: number;
  net_charge: number;
  bonds_count: number;
  angles_count: number;
  dihedrals_count: number;
  impropers_count?: number;
  pairs_count: number;
  source_hint: string;
  warnings: string[];
}

export interface MdBundleExportResult {
  schema: string;
  engine: string;
  bundle_dir: string;
  files: string[];
  molnova_scene_path: string;
  provenance_path: string;
  sha256_chain: ProvenanceSha256Chain;
  parameter_provenance?: string;
  dihedrals_count?: number;
  impropers_count?: number;
  pairs_count?: number;
}

export interface SolventSpec {
  id: string;
  name: string;
  resname: string;
  formula: string;
  boiling_point_c: number;
  liquid_density_g_cm3: number;
  role: string;
}

export interface SlabBuildReport {
  blend_report: BlendBoxReport;
  box_a_ang: number;
  box_b_ang: number;
  box_c_ang: number;
  vacuum_gap_ang: number;
  evap_z_nm: number;
  energygrps: string[];
  solvent_id?: string | null;
  solvent_count: number;
  additive_id?: string | null;
  additive_count: number;
}

export interface ItpRefinementReport {
  refined_itp: string;
  charges_patched: number;
  dihedrals_patched: number;
  net_charge_after: number;
  source_method: string;
  charge_model: string;
  refined_itp_sha256: string;
}

export interface OpvBatchIngestReport {
  total_records: number;
  accepted_count: number;
  needs_review_count: number;
  rejected_count: number;
  items: Array<{
    index: number;
    name: string;
    role: string;
    doi: string;
    ok: boolean;
    needs_review: boolean;
    polymer_n1_compliant: boolean;
    lint_errors: number;
    lint_warnings: number;
    clash_count: number;
    issues: string[];
    ssot_folder?: string | null;
  }>;
}

export interface EcosystemHandoffResult {
  ok: boolean;
  target: string;
  executable_detected: boolean;
  executable_path: string | null;
  launched: boolean;
  artifact_path: string;
  cli_command: string;
}

export interface WorkflowProposal {
  query: string;
  intent_capabilities: string[];
  matched_skills: Array<{
    id: string;
    name: string;
    description: string;
    sha256: string;
  }>;
  selected_workflow: WorkflowSpec;
  runnable: boolean;
  missing_dependencies: string[];
  status_reason: string;
  explanation: string;
}
