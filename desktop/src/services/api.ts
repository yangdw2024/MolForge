import type {
  A2UIBlock,
  AnalysisCatalogItem,
  AnalysisRunResult,
  Atoms2DPayload,
  BinaryMoleculeData,
  BondStereo,
  CalChemRunResult,
  CanvasAnnotation,
  CopolymerPlan,
  ConservationReport,
  DocumentSummary,
  ElementInfo,
  ExternalEngineStatus,
  FragmentInfo,
  GromacsPipelineResult,
  LibraryMoleculeEntry,
  LintReport,
  LlmPreferences,
  MonomerSlotSummary,
  MultiwfnRunResult,
  QcParsedOrbitalResult,
  ScaffoldEntry,
  SsotExportResultItem,
  StudioJob,
  Style2DMetrics,
  StylePreset2D,
  TightBindingResult,
  BlendBoxReport,
  DimerBuildReport,
  EcosystemHandoffResult,
  ItpRefinementReport,
  MdBundleExportResult,
  OpvBatchIngestReport,
  OpvMoleculeV1,
  OpvQcCouplingsV1,
  QcEngineExportId,
  SlabBuildReport,
  SolventSpec,
  VisualVerifyReport,
  XlsxExportStats,
} from "../types/studio";

export interface HostParamSpec {
  name: string;
  param_type: string;
  default_value: string;
}

export interface HostFunctionSpec {
  name: string;
  category: string;
  signature: string;
  summary: string;
  mutates: boolean;
  // Present only on v0.29.0+ servers; optional so older backends stay compatible.
  params?: HostParamSpec[];
  return_type?: string;
}

export type BundleFileStatus = "ok" | "mismatch" | "missing" | "unreadable";

export interface BundleFileCheck {
  path: string;
  expected_sha256: string;
  actual_sha256: string;
  status: BundleFileStatus;
}

export interface BundleVerificationReport {
  ok: boolean;
  bundle_dir: string;
  schema_versions: string[];
  checked_files: number;
  mismatches: number;
  missing_files: number;
  errors: string[];
  checks: BundleFileCheck[];
}

export function resolveApiBase(): string {
  if (typeof window === "undefined") return "http://127.0.0.1:18765";
  if (window.location.protocol === "file:" || window.molforgeDesktop?.isElectron) {
    return "http://127.0.0.1:18765";
  }
  return "";
}

async function requestJson<T>(path: string, init?: RequestInit): Promise<T> {
  const base = resolveApiBase();
  const desktopApi = typeof window !== "undefined" ? window.molforgeDesktop?.api : undefined;
  let lastErr: unknown;
  for (let attempt = 0; attempt < 2; attempt++) {
    try {
      if (desktopApi) {
        const res = await desktopApi.request(path, {
          method: init?.method,
          body: typeof init?.body === "string" ? init.body : undefined,
          headers: init?.headers as Record<string, string> | undefined,
        });
        const data = res.data as { error?: string } | null;
        if (!res.ok) {
          throw new Error(data?.error || `HTTP ${res.status}`);
        }
        return res.data as T;
      }
      const res = await fetch(`${base}${path}`, {
        headers: { "Content-Type": "application/json", ...(init?.headers ?? {}) },
        ...init,
      });
      const data = await res.json();
      if (!res.ok) {
        throw new Error(data?.error || `HTTP ${res.status}`);
      }
      return data as T;
    } catch (err) {
      lastErr = err;
      if (attempt === 0) {
        await new Promise((r) => setTimeout(r, 140));
      }
    }
  }
  throw lastErr instanceof Error ? lastErr : new Error(String(lastErr));
}

export function decodeBinaryMolecule(buffer: ArrayBuffer): BinaryMoleculeData {
  const view = new DataView(buffer);
  const magic = view.getUint32(0, true);
  if (magic !== 0x4d4f4c46) {
    throw new Error("Invalid MolForge binary stream magic");
  }
  const numAtoms = view.getUint32(8, true);
  const numBonds = view.getUint32(12, true);
  const revision = view.getUint32(16, true);
  const hasCell = view.getUint32(20, true) === 1;

  let offset = 32;
  const coords = new Float32Array(buffer, offset, numAtoms * 3);
  offset += numAtoms * 3 * 4;

  const atomicNumbers = new Uint8Array(buffer, offset, numAtoms);
  const zPad = (4 - (numAtoms % 4)) % 4;
  offset += numAtoms + zPad;

  const vdwRadii = new Float32Array(buffer, offset, numAtoms);
  offset += numAtoms * 4;

  const atomRgba = new Uint8Array(buffer, offset, numAtoms * 4);
  offset += numAtoms * 4;

  const bondPairs = new Uint32Array(buffer, offset, numBonds * 2);
  offset += numBonds * 2 * 4;

  const bondOrders = new Uint8Array(buffer, offset, numBonds);
  const boPad = (4 - (numBonds % 4)) % 4;
  offset += numBonds + boPad;

  let boxOrigin: Float32Array | undefined;
  let cellMatrix: Float32Array | undefined;
  if (hasCell && offset + 48 <= buffer.byteLength) {
    boxOrigin = new Float32Array(buffer, offset, 3);
    offset += 12;
    cellMatrix = new Float32Array(buffer, offset, 9);
  }

  let minX = Infinity;
  let minY = Infinity;
  let minZ = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let maxZ = -Infinity;

  for (let i = 0; i < numAtoms; i++) {
    const x = coords[i * 3];
    const y = coords[i * 3 + 1];
    const z = coords[i * 3 + 2];
    if (x < minX) minX = x;
    if (y < minY) minY = y;
    if (z < minZ) minZ = z;
    if (x > maxX) maxX = x;
    if (y > maxY) maxY = y;
    if (z > maxZ) maxZ = z;
  }

  if (hasCell && boxOrigin && cellMatrix) {
    const ox = boxOrigin[0];
    const oy = boxOrigin[1];
    const oz = boxOrigin[2];
    for (let mask = 0; mask < 8; mask++) {
      const a = mask & 1 ? 1 : 0;
      const b = mask & 2 ? 1 : 0;
      const c = mask & 4 ? 1 : 0;
      const cx = ox + a * cellMatrix[0] + b * cellMatrix[3] + c * cellMatrix[6];
      const cy = oy + a * cellMatrix[1] + b * cellMatrix[4] + c * cellMatrix[7];
      const cz = oz + a * cellMatrix[2] + b * cellMatrix[5] + c * cellMatrix[8];
      if (cx < minX) minX = cx;
      if (cy < minY) minY = cy;
      if (cz < minZ) minZ = cz;
      if (cx > maxX) maxX = cx;
      if (cy > maxY) maxY = cy;
      if (cz > maxZ) maxZ = cz;
    }
  }

  const cx = numAtoms > 0 ? 0.5 * (minX + maxX) : 0;
  const cy = numAtoms > 0 ? 0.5 * (minY + maxY) : 0;
  const cz = numAtoms > 0 ? 0.5 * (minZ + maxZ) : 0;
  const dx = maxX - minX;
  const dy = maxY - minY;
  const dz = maxZ - minZ;
  const boundingRadius = numAtoms > 0 ? Math.max(2.2, 0.5 * Math.hypot(dx, dy, dz)) : 4.0;

  return {
    numAtoms,
    numBonds,
    revision,
    coords,
    atomicNumbers,
    vdwRadii,
    atomRgba,
    bondPairs,
    bondOrders,
    hasCell,
    boxOrigin,
    cellMatrix,
    center: [cx, cy, cz],
    boundingRadius,
  };
}

export const molApi = {
  health: () =>
    requestJson<{ ok: boolean; version: string; document: DocumentSummary }>("/api/health"),
  getDocument: () => requestJson<DocumentSummary>("/api/document"),
  async getBinaryMolecule(): Promise<BinaryMoleculeData> {
    const desktopApi = typeof window !== "undefined" ? window.molforgeDesktop?.api : undefined;
    if (desktopApi) {
      const bytes = await desktopApi.requestBinary("/api/document/binary");
      const copy = new Uint8Array(bytes.byteLength);
      copy.set(bytes);
      return decodeBinaryMolecule(copy.buffer);
    }
    const res = await fetch(`${resolveApiBase()}/api/document/binary`);
    if (!res.ok) throw new Error(`Binary fetch failed: HTTP ${res.status}`);
    return decodeBinaryMolecule(await res.arrayBuffer());
  },
  getAtoms2D: () => requestJson<Atoms2DPayload>("/api/atoms"),
  getElements: () => requestJson<{ elements: ElementInfo[] }>("/api/elements"),
  getFragments: () => requestJson<{ fragments: FragmentInfo[] }>("/api/fragments"),
  getLibraryPresets: () => requestJson<{ items: LibraryMoleculeEntry[] }>("/api/library/presets"),
  inspectSmilesBatch: (items: Array<{ name: string; smiles: string; category?: string }>) =>
    requestJson<{ ok: boolean; items: Array<LibraryMoleculeEntry & { ok: boolean }> }>(
      "/api/library/inspect_smiles",
      { method: "POST", body: JSON.stringify({ items }) }
    ),
  buildSmiles: (smiles: string, name?: string) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/build/smiles", {
      method: "POST",
      body: JSON.stringify({ smiles, name }),
    }),
  loadPreset: (id: string) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/build/preset", {
      method: "POST",
      body: JSON.stringify({ id }),
    }),
  openFile: (path: string) =>
    requestJson<{ ok: boolean; parse_ms: number; document: DocumentSummary }>("/api/open", {
      method: "POST",
      body: JSON.stringify({ path }),
    }),
  exportMforgeBytes: (name?: string) =>
    requestJson<{ ok: boolean; base64: string; document: DocumentSummary }>(
      "/api/project/export_mforge_bytes",
      { method: "POST", body: JSON.stringify({ name }) }
    ),
  importMforgeBytes: (base64: string, source_path?: string) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>(
      "/api/project/import_mforge_bytes",
      { method: "POST", body: JSON.stringify({ base64, source_path }) }
    ),
  exportFile: (
    format: "pdb" | "xyz" | "mol" | "gjf" | "rest" | "cdxml",
    extra?: { style?: StylePreset2D; multipage?: boolean }
  ) =>
    requestJson<{ ok: boolean; filename: string; content: string }>("/api/export", {
      method: "POST",
      body: JSON.stringify({ format, ...(extra ?? {}) }),
    }),
  setBondStereo: (bond_id: number, stereo: BondStereo) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/set_bond_stereo", {
      method: "POST",
      body: JSON.stringify({ bond_id, stereo }),
    }),
  setAtomProps2D: (params: {
    atom_id: number;
    label_override?: string | null;
    attachment_point?: number | null;
    lock_2d?: boolean;
  }) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/set_atom_props_2d", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  moveAtoms2D: (moves: Array<{ atom_id: number; x2: number; y2: number }>) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/move_atoms_2d", {
      method: "POST",
      body: JSON.stringify({ moves }),
    }),
  addChain: (params: {
    start_atom?: number;
    origin?: [number, number];
    angle_rad?: number;
    length: number;
    bond_len?: number;
  }) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/add_chain", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  duplicateSelection: (atom_ids: number[], offset_2d?: [number, number]) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/duplicate_selection", {
      method: "POST",
      body: JSON.stringify({ atom_ids, offset_2d }),
    }),
  editAnnotation: (params: {
    action: "add" | "update" | "delete";
    annotation?: CanvasAnnotation;
    id?: number;
  }) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/annotation", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  setStyle2D: (style: StylePreset2D) =>
    requestJson<{ ok: boolean; style_2d: StylePreset2D; metrics: Style2DMetrics; document: DocumentSummary }>(
      "/api/edit/set_style_2d",
      { method: "POST", body: JSON.stringify({ style }) }
    ),
  lint2D: (allowlist: string[] = []) =>
    requestJson<LintReport>("/api/chemistry/lint_2d", {
      method: "POST",
      body: JSON.stringify({ allowlist }),
    }),
  declash2D: (max_passes = 6, apply = true) =>
    requestJson<{
      ok: boolean;
      clashes_before: number;
      clashes_after: number;
      moved_atoms: number;
      locked_atoms: number;
      rotations_applied: number;
      median_bond_len: number;
      document: DocumentSummary;
    }>("/api/edit/declash_2d", {
      method: "POST",
      body: JSON.stringify({ max_passes, apply }),
    }),
  alignConformationLocks: () =>
    requestJson<{
      ok: boolean;
      flips_applied: number;
      pairs_aligned: string[];
      document: DocumentSummary;
    }>("/api/edit/align_conformation_locks", {
      method: "POST",
      body: "{}",
    }),
  lintFix: (action: "declash_aliphatic" | "align_conformation_locks" | "swap_3halo_to_4halo") =>
    requestJson<{ ok: boolean; fixed: number; document: DocumentSummary }>("/api/edit/lint_fix", {
      method: "POST",
      body: JSON.stringify({ action }),
    }),
  getScaffolds: () =>
    requestJson<{ ok: boolean; count: number; items: ScaffoldEntry[] }>("/api/scaffolds"),
  getMonomerSlots: () =>
    requestJson<{ ok: boolean; slot_a: MonomerSlotSummary | null; slot_b: MonomerSlotSummary | null }>(
      "/api/polymer/monomer_slots"
    ),
  stashMonomer: (params: { slot: "A" | "B"; clear?: boolean; smiles?: string; name?: string }) =>
    requestJson<{ ok: boolean; slot_a: MonomerSlotSummary | null; slot_b: MonomerSlotSummary | null }>(
      "/api/polymer/stash_monomer",
      { method: "POST", body: JSON.stringify(params) }
    ),
  assemblePolymer2D: (
    ratio_a: number,
    ratio_b: number,
    add_bracket = true,
    extra?: { use_stashed_a?: boolean; monomer_b_smiles?: string; monomer_b_name?: string }
  ) =>
    requestJson<{
      ok: boolean;
      plan: CopolymerPlan;
      conservation: ConservationReport;
      document: DocumentSummary;
    }>("/api/polymer/assemble_2d", {
      method: "POST",
      body: JSON.stringify({ ratio_a, ratio_b, add_bracket, ...(extra ?? {}) }),
    }),
  swapRegioisomer: (atom_a: number, atom_b: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/polymer/swap_regioisomer", {
      method: "POST",
      body: JSON.stringify({ atom_a, atom_b }),
    }),
  exportSsotBundle: (out_dir: string, role = "molecule", source_note = "MolForge Studio", svg?: string) =>
    requestJson<{ ok: boolean; result: SsotExportResultItem }>("/api/export/ssot_bundle", {
      method: "POST",
      body: JSON.stringify({ out_dir, role, source_note, svg }),
    }),
  reverseSyncCdxml: (path: string, recursive = true) =>
    requestJson<{
      ok: boolean;
      mode: "file" | "directory";
      count: number;
      result: SsotExportResultItem | null;
      results: SsotExportResultItem[];
    }>("/api/sync/cdxml_reverse", {
      method: "POST",
      body: JSON.stringify({ path, recursive }),
    }),
  exportOoxmlXlsx: (params: {
    source_dir?: string;
    out_path?: string;
    include_base64?: boolean;
  }) =>
    requestJson<{
      ok: boolean;
      out_path: string | null;
      stats: XlsxExportStats;
      base64?: string | null;
    }>("/api/export/ooxml_xlsx", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  opvExportMolecule: (params: {
    role?: string;
    smiles?: string;
    repeat_unit_smiles?: string;
    polymer_class?: string;
    unit2_smiles?: string;
    unit1_mol_frac?: number;
    doi?: string;
    title?: string;
    blend_partner?: string;
    pce_pct?: number;
    voc_v?: number;
    jsc_ma_cm2?: number;
    ff_pct?: number;
    embed_xyz?: boolean;
    out_path?: string;
  }) =>
    requestJson<{ ok: boolean; out_path: string | null; contract: OpvMoleculeV1 }>(
      "/api/opv/export_molecule",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvImportMolecule: (params: { contract?: OpvMoleculeV1; path?: string; apply?: boolean }) =>
    requestJson<{ ok: boolean; applied: boolean; report: VisualVerifyReport; document: DocumentSummary }>(
      "/api/opv/import_molecule",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvOcsrExtract: (params: {
    image_path?: string;
    hint_name?: string;
    manual_smiles?: string;
    role?: string;
    doi?: string;
    blend_partner?: string;
    pce_pct?: number;
    repeat_unit_smiles?: string;
    polymer_class?: string;
    unit2_smiles?: string;
    unit1_mol_frac?: number;
    apply?: boolean;
  }) =>
    requestJson<{ ok: boolean; applied: boolean; report: VisualVerifyReport; document: DocumentSummary }>(
      "/api/opv/ocsr_extract",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvBuildDimer3D: (params: {
    d_pi_ang?: number;
    slip_x_ang?: number;
    slip_y_ang?: number;
    twist_deg?: number;
    acceptor_smiles?: string;
    acceptor_name?: string;
    acceptor_scaffold?: string;
    acceptor_preset?: string;
  }) =>
    requestJson<{ ok: boolean; report: DimerBuildReport; document: DocumentSummary }>(
      "/api/opv/build_dimer_3d",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvBuildBlendBox3D: (params: {
    count_a?: number;
    count_b?: number;
    target_density_g_cm3?: number;
    partner_smiles?: string;
    partner_name?: string;
    partner_preset?: string;
  }) =>
    requestJson<{ ok: boolean; report: BlendBoxReport; document: DocumentSummary }>(
      "/api/opv/build_blend_box_3d",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvExportMdBundle: (params: {
    out_dir: string;
    engine?: "dynamol" | "gromacs" | "lammps";
    temp_k?: number;
    dt_ps?: number;
    nsteps?: number;
    include_lammps?: boolean;
    source_smiles?: string;
    qc_couplings?: import("../types/studio").OpvQcCouplingsV1;
    external_itp_text?: string;
    thin_film_3dc?: boolean;
    hpc_scheduler?: string;
    energygrps?: string[];
    freezegrps?: string[];
    evap_z_nm?: number;
  }) =>
    requestJson<{ ok: boolean; result: MdBundleExportResult }>("/api/opv/export_md_bundle", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  verifyOpvBundle: (bundleDir: string) =>
    requestJson<{ ok: boolean; report: BundleVerificationReport }>("/api/opv/verify-bundle", {
      method: "POST",
      body: JSON.stringify({ bundle_dir: bundleDir }),
    }),
  opvQcCouplings: (params: {
    out_dir: string;
    xc?: string;
    basis?: string;
    charge?: number;
    multiplicity?: number;
    gpu?: boolean;
    write_fchk?: boolean;
    frag_split?: number;
  }) =>
    requestJson<{ ok: boolean; couplings: import("../types/studio").OpvQcCouplingsV1 }>(
      "/api/opv/qc_couplings",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvFitDihedralRb: (params: {
    points: Array<[number, number]>;
    energies_in_kcal?: boolean;
  }) =>
    requestJson<{
      ok: boolean;
      rb_coeffs_kj_mol: [number, number, number, number, number, number];
      rmse_kj_mol: number;
    }>("/api/opv/fit_dihedral_rb", { method: "POST", body: JSON.stringify(params) }),
  opvImportItp: (params: { itp_text: string }) =>
    requestJson<{ ok: boolean; summary: import("../types/studio").ExternalItpSummary }>(
      "/api/opv/import_itp",
      { method: "POST", body: JSON.stringify(params) }
    ),
  opvHandoff: (params: {
    target: "molnova" | "wavecraft" | "dynamol" | "calchem";
    out_dir: string;
    wavefunction_path?: string;
    launch?: boolean;
  }) =>
    requestJson<{ ok: boolean; result: EcosystemHandoffResult }>("/api/opv/handoff", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  opvLakeStatus: () =>
    requestJson<{ ok: boolean; status: OpvLakeStatus }>("/api/opv/lake/status"),
  opvLakeSearch: (params: { query?: string; role?: string; limit?: number }) =>
    requestJson<{ ok: boolean; result: OpvLakeSearchResult }>("/api/opv/lake/search", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  opvLakeLoad: (params: { identifier: string; apply?: boolean }) =>
    requestJson<{
      ok: boolean;
      applied: boolean;
      contract: OpvMoleculeV1;
      report: VisualVerifyReport;
      document: DocumentSummary;
    }>("/api/opv/lake/load", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  opvLakeScreen: (params: {
    donor: string;
    acceptor: string;
    third?: string;
    system_type?: "binary" | "ternary";
    solvent?: string;
    additive?: string;
    top_k?: number;
  }) =>
    requestJson<{ ok: boolean; screening: OpvLakeScreeningResult }>("/api/opv/lake/screen", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  undo: () =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/undo", {
      method: "POST",
      body: "{}",
    }),
  redo: () =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/redo", {
      method: "POST",
      body: "{}",
    }),
  clean3D: () =>
    requestJson<{ ok: boolean; message: string; document: DocumentSummary }>(
      "/api/edit/clean_3d",
      { method: "POST", body: "{}" }
    ),
  addAtom: (params: { atomic_num: number; bond_to?: number; pos_2d?: [number, number] }) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/add_atom", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  addBond: (atom_a: number, atom_b: number, order = 1) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/add_bond", {
      method: "POST",
      body: JSON.stringify({ atom_a, atom_b, order }),
    }),
  deleteBond: (bond_id: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/delete_bond", {
      method: "POST",
      body: JSON.stringify({ bond_id }),
    }),
  cycleBondOrder: (bond_id: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/cycle_bond_order", {
      method: "POST",
      body: JSON.stringify({ bond_id }),
    }),
  setBondOrder: (bond_id: number, order: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/set_bond_order", {
      method: "POST",
      body: JSON.stringify({ bond_id, order }),
    }),
  setAtomCharge: (atom_id: number, charge: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/set_atom_charge", {
      method: "POST",
      body: JSON.stringify({ atom_id, charge }),
    }),
  changeElement: (atom_id: number, atomic_num: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/change_element", {
      method: "POST",
      body: JSON.stringify({ atom_id, atomic_num }),
    }),
  addRing: (params: {
    size: number;
    aromatic: boolean;
    hetero?: Record<number, number>;
    attach_to?: number;
    center_2d?: [number, number];
  }) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/add_ring", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  insertFragment: (params: {
    fragment_id: string;
    anchor_atom_id?: number;
    attach_to_existing?: boolean;
  }) =>
    requestJson<{ ok: boolean; message: string; document: DocumentSummary }>(
      "/api/edit/insert_fragment",
      { method: "POST", body: JSON.stringify(params) }
    ),
  moveAtom: (atom_id: number, pos_2d: [number, number]) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/move_atom", {
      method: "POST",
      body: JSON.stringify({ atom_id, pos_2d: { x: pos_2d[0], y: pos_2d[1] } }),
    }),
  deleteAtoms: (atomIds: number[]) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/delete_atoms", {
      method: "POST",
      body: JSON.stringify({ atom_ids: atomIds }),
    }),
  deleteIndices: (indices: number[]) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/delete_indices", {
      method: "POST",
      body: JSON.stringify({ indices }),
    }),
  setChargeSpin: (charge: number, multiplicity: number) =>
    requestJson<{ ok: boolean; document: DocumentSummary }>("/api/edit/set_charge_spin", {
      method: "POST",
      body: JSON.stringify({ charge, multiplicity }),
    }),
  computeTB: () =>
    requestJson<TightBindingResult>("/api/qc/tight_binding", { method: "POST", body: "{}" }),
  parseQcLog: (path: string) =>
    requestJson<QcParsedOrbitalResult>("/api/qc/parse_log", {
      method: "POST",
      body: JSON.stringify({ path }),
    }),
  exportQcInput: (kind: QcEngineExportId, route?: string, method?: string, basis?: string) =>
    requestJson<{ ok: boolean; engine: string; content: string }>("/api/qc/export_input", {
      method: "POST",
      body: JSON.stringify({ kind, engine: kind, route, method, basis }),
    }),
  getAnalysisCatalog: () =>
    requestJson<{ items: AnalysisCatalogItem[] }>("/api/analysis/catalog"),
  runAnalysis: (analysis_id: string) =>
    requestJson<{ ok: boolean; result: AnalysisRunResult }>("/api/analysis/run", {
      method: "POST",
      body: JSON.stringify({ analysis_id }),
    }),
  listJobs: () => requestJson<{ jobs: StudioJob[] }>("/api/jobs"),
  submitJob: (kind: string, label: string, params?: Record<string, unknown>) =>
    requestJson<{ ok: boolean; job: StudioJob }>("/api/jobs/submit", {
      method: "POST",
      body: JSON.stringify({ kind, label, params }),
    }),
  cancelJob: (job_id: string) =>
    requestJson<{ ok: boolean; job: StudioJob }>("/api/jobs/cancel", {
      method: "POST",
      body: JSON.stringify({ job_id }),
    }),
  getPreferences: () => requestJson<LlmPreferences>("/api/preferences"),
  savePreferences: (prefs: {
    base_url?: string;
    model?: string;
    api_key?: string;
    temperature?: number;
    max_tokens?: number;
    reasoning_effort?: string;
  }) =>
    requestJson<{ ok: boolean }>("/api/preferences", {
      method: "POST",
      body: JSON.stringify(prefs),
    }),
  getEnginesStatus: () =>
    requestJson<{ engines: ExternalEngineStatus[]; calchem_basis_sets: string[] }>(
      "/api/engines/status"
    ),
  configureEngine: (tool_id: string, executable_path: string) =>
    requestJson<{ engines: ExternalEngineStatus[]; calchem_basis_sets: string[] }>(
      "/api/engines/configure",
      { method: "POST", body: JSON.stringify({ tool_id, executable_path }) }
    ),
  runCalchem: (params: {
    mode?: "sp" | "opt";
    method?: string;
    basis?: string;
    max_steps?: number;
  }) =>
    requestJson<CalChemRunResult>("/api/qc/run_calchem", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  runXtb: (params: { gfn_level?: number; apply_geometry?: boolean; method?: string; optimize?: boolean }) =>
    requestJson<{
      ok: boolean;
      engine: string;
      energy_hartree: number | null;
      converged?: boolean | null;
      timed_out?: boolean;
      exit_code?: number;
      workdir?: string;
      message: string;
      error?: string | null;
      stdout_tail: string;
    }>("/api/qc/run_xtb", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  getMlipStatus: () =>
    requestJson<{
      ok: boolean;
      runtime: Record<string, unknown>;
      engines: Array<{ id: string; label: string; category: string; available: boolean; note: string }>;
    }>("/api/qc/mlip/status"),
  runMlip: (params: {
    engine: string;
    fmax?: number;
    max_steps?: number;
    apply_geometry?: boolean;
  }) =>
    requestJson<{
      ok: boolean;
      engine: string;
      energy_hartree: number | null;
      energy_ev: number | null;
      energy_kcal_mol: number | null;
      fmax_ev_ang: number | null;
      steps: number | null;
      converged: boolean;
      elapsed_ms: number;
      error?: string | null;
    }>("/api/qc/run_mlip", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  indigoKekule: (smiles: string) =>
    requestJson<{
      ok: boolean;
      smiles: string;
      formula: string;
      mol_weight: number;
      num_rings: number;
      inchikey: string;
      has_lowercase_aromatic: boolean;
      engine: string;
    }>("/api/chemistry/indigo_kekule", {
      method: "POST",
      body: JSON.stringify({ smiles }),
    }),
  validateGuardrails: (params: {
    smiles: string;
    label?: string;
    role?: string;
    expected_formula?: string;
    expected_rings?: number;
    expected_mw?: number;
  }) =>
    requestJson<{
      passed: boolean;
      gates: Array<{ gate: string; passed: boolean; message: string }>;
      errors: string[];
      metrics: Record<string, unknown>;
    }>("/api/chemistry/guardrails", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  listScaffolds: () =>
    requestJson<{
      ok: boolean;
      count: number;
      items: Array<{ name: string; role: string; family: string; smiles: string; formula: string; mol_weight: number; num_rings: number; inchikey: string }>;
    }>("/api/scaffolds"),
  mutateScaffold: (scaffold_id: string, atom_swaps: Record<string, string>) =>
    requestJson<{ ok: boolean; scaffold_id: string; smiles: string; formula: string; mol_weight: number; inchikey: string; engine: string }>("/api/scaffolds/mutate", {
      method: "POST",
      body: JSON.stringify({ scaffold_id, atom_swaps }),
    }),
  buildPolymer: (params: { smiles: string; n?: number; head_atom?: number; tail_atom?: number; upgrade_from_n?: number }) =>
    requestJson<{ ok: boolean; smiles: string; formula: string; mol_weight: number; num_rings: number; inchikey: string; degree_n: number; self_verified_inchikey?: boolean | null }>("/api/polymer/build", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  runExternalQc: (params: { engine: "orca" | "gaussian"; keywords?: string; method?: string; basis?: string }) =>
    requestJson<{
      ok: boolean;
      status: string;
      engine: string;
      exit_code: number;
      energy_hartree: number | null;
      timed_out: boolean;
      workdir: string;
      stdout_tail: string;
    }>("/api/qc/run_external", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  runMultiwfn: (params: { analysis_id: string; input_file?: string }) =>
    requestJson<MultiwfnRunResult>("/api/analysis/run_multiwfn", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  generateGromacs: (params: {
    temp_k?: number;
    pressure_bar?: number;
    nsteps_md?: number;
    dt_ps?: number;
  }) =>
    requestJson<GromacsPipelineResult>("/api/md/generate_gromacs", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  aiChat: (prompt: string) =>
    requestJson<{
      reply: string;
      a2ui_blocks: A2UIBlock[];
      document: DocumentSummary;
      offline?: boolean;
      offline_reason?: string;
      document_replaced?: boolean;
    }>("/api/ai/chat", {
      method: "POST",
      body: JSON.stringify({ prompt }),
    }),
  getHubResources: (query?: string, kind?: string) => {
    const qs = new URLSearchParams();
    if (query) qs.set("query", query);
    if (kind && kind !== "all") qs.set("kind", kind);
    const suffix = qs.toString() ? `?${qs.toString()}` : "";
    return requestJson<{ ok: boolean; items: import("../types/studio").HubResource[] }>(
      `/api/hub/resources${suffix}`
    );
  },
  getHubCapabilities: () =>
    requestJson<{ ok: boolean; capabilities: import("../types/studio").CapabilitySpec[] }>(
      "/api/hub/capabilities"
    ),
  toggleHubFavorite: (id: string) =>
    requestJson<{ ok: boolean; id: string; favorite: boolean }>("/api/hub/favorite", {
      method: "POST",
      body: JSON.stringify({ id }),
    }),
  toggleHubPin: (id: string) =>
    requestJson<{ ok: boolean; id: string; pinned: boolean }>("/api/hub/pin", {
      method: "POST",
      body: JSON.stringify({ id }),
    }),
  importSkillMd: (markdown: string, source = "local://import", capabilities: string[] = []) =>
    requestJson<{ ok: boolean; skill: Record<string, unknown> }>("/api/skills/import", {
      method: "POST",
      body: JSON.stringify({ markdown, source, capabilities }),
    }),
  getWorkflowsCatalog: () =>
    requestJson<{ ok: boolean; workflows: import("../types/studio").WorkflowSpec[] }>(
      "/api/workflows/catalog"
    ),
  getWorkflowRuns: () =>
    requestJson<{ ok: boolean; runs: import("../types/studio").WorkflowRun[] }>(
      "/api/workflows/runs"
    ),
  runWorkflow: (workflow_id: string, approved = false, params?: Record<string, unknown>) =>
    requestJson<{ ok: boolean; run: import("../types/studio").WorkflowRun }>(
      "/api/workflows/run",
      {
        method: "POST",
        body: JSON.stringify({ workflow_id, approved, params }),
      }
    ),
  planWorkflow: (query: string) =>
    requestJson<{ ok: boolean; proposal: import("../types/studio").WorkflowProposal }>(
      "/api/ai/plan_workflow",
      {
        method: "POST",
        body: JSON.stringify({ query }),
      }
    ),
  evalCodeMode: (
    params: string | { script: string; max_operations?: number },
    max_operations?: number
  ) => {
    const request =
      typeof params === "string"
        ? { script: params, max_operations }
        : { script: params.script, max_operations: params.max_operations };
    return requestJson<{
      ok: boolean;
      value?: unknown;
      result?: unknown;
      logs?: string[];
      operations_cap?: number;
      active_molecule?: {
        name: string;
        formula: string;
        atom_count: number;
        bond_count: number;
      };
      diagnostic?: {
        code: string;
        message: string;
        line: number | null;
        column: number | null;
        how_to_fix: string;
        logs: string[];
      };
    }>("/api/ai/eval", {
      method: "POST",
      body: JSON.stringify(request),
    });
  },
  getAiDoctor: () =>
    requestJson<{
      name: string;
      version: string;
      build: { git_head: string; target: string; profile: string; rustc: string };
      mcp: {
        protocols: string[];
        framing: string[];
        code_mode: {
          tool: string;
          engine: string;
          default_max_operations: number;
          hard_max_operations: number;
          host_function_count: number;
          host_functions: string[];
        };
      };
      engines: unknown[];
      code_mode_catalog?: HostFunctionSpec[];
    }>("/api/ai/doctor"),
  // Backwards-compatible alias of `getAiDoctor` (older callers).
  fetchDoctor: () =>
    requestJson<{
      name: string;
      version: string;
      build: { git_head: string; target: string; profile: string; rustc: string };
      mcp: {
        protocols: string[];
        framing: string[];
        code_mode: {
          tool: string;
          engine: string;
          default_max_operations: number;
          hard_max_operations: number;
          host_function_count: number;
          host_functions: string[];
        };
      };
      engines: unknown[];
      code_mode_catalog?: HostFunctionSpec[];
    }>("/api/ai/doctor"),
  computeReorganizationEnergy: (params: {
    carrier?: "hole" | "electron";
    e_n_n?: number;
    e_n_i?: number;
    e_i_i?: number;
    e_i_n?: number;
    path_n_n?: string;
    path_n_i?: string;
    path_i_i?: string;
    path_i_n?: string;
  }) =>
    requestJson<{
      ok: boolean;
      carrier: string;
      e_n_n: number;
      e_n_i: number;
      e_i_i: number;
      e_i_n: number;
      lambda1_hartree: number;
      lambda2_hartree: number;
      lambda_total_hartree: number;
      lambda1_ev: number;
      lambda2_ev: number;
      lambda_total_ev: number;
      lambda_total_mev: number;
      lambda_total_kcal: number;
    }>("/api/qc/reorganization_energy", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  orientMolecule: (apply = false) =>
    requestJson<{
      ok: boolean;
      orientation: {
        rotation_3x3: [
          [number, number, number],
          [number, number, number],
          [number, number, number],
        ];
        center_angstrom: [number, number, number];
        axis_used: string;
        core_atoms: number[];
        core_eig_ratio: [number, number];
        core_tilt_in_pca_deg: number;
        core_vs_pca_rot_deg: number;
      };
      document: DocumentSummary | null;
    }>("/api/geometry/orient", {
      method: "POST",
      body: JSON.stringify({ apply }),
    }),
  alignBatch: (params: {
    reference_path: string;
    target_paths: string[];
    allow_halogen_swap?: boolean;
  }) =>
    requestJson<{
      ok: boolean;
      reference_name: string;
      reference_axis: string;
      core_atoms: number[];
      items: Array<{
        path: string;
        name?: string;
        ok: boolean;
        method?: string;
        matched_count?: number;
        used_core_count?: number;
        rmsd_angstrom?: number;
        max_residual_angstrom?: number;
        mpp_angstrom?: number | null;
        sdp_angstrom?: number | null;
        primary_torsion_deg?: number | null;
        error?: string;
      }>;
    }>("/api/geometry/align_batch", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  buildDeliveryPackage: (params: {
    input_paths: string[];
    output_dir: string;
    package_name?: string;
    reference_path?: string;
    asset_dir?: string;
    allow_halogen_swap?: boolean;
  }) =>
    requestJson<{
      ok: boolean;
      output_dir: string;
      package_dir: string;
      zip_path: string;
      zip_verified: boolean;
      zip_entries: number;
      total_files: number;
      molecule_count: number;
      manifest_sha256: string;
      rows: Array<Record<string, unknown>>;
    }>("/api/delivery/build_package", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  exportProvenanceBundle: (params: {
    engine_name?: string;
    engine_version?: string;
    method?: string;
    basis?: string;
    keywords?: string;
    artifact_paths?: string[];
    output_dir?: string;
  }) =>
    requestJson<{
      ok: boolean;
      bundle: Record<string, unknown>;
      manifest_path: string | null;
      structure_xyz_path: string | null;
    }>("/api/provenance/export", {
      method: "POST",
      body: JSON.stringify(params),
    }),
  validateProvenanceBundle: (bundle: Record<string, unknown>) =>
    requestJson<{
      valid: boolean;
      schema_version: string | null;
      errors: string[];
      warnings: string[];
    }>("/api/provenance/validate", {
      method: "POST",
      body: JSON.stringify({ bundle }),
    }),
  validateChemistry: () =>
    requestJson<{
      ok: boolean;
      validation: { valid: boolean; charge: number; multiplicity: number; total_electrons: number; issues: Array<Record<string, unknown>> };
      aromaticity: { aromatic_rings: number[][]; aromatic_atoms: number[]; aromatic_bonds: number };
      stereocenters: Array<{ atom_id: number; parity: string; signed_volume: number }>;
      sync_2d_3d: { consistent: boolean; issues: string[] };
    }>("/api/chemistry/validate", {
      method: "POST",
      body: JSON.stringify({}),
    }),
  diagnoseEngines: () =>
    requestJson<{
      ok: boolean;
      diagnostics: Array<{
        id: string;
        name: string;
        available: boolean;
        executable_path: string | null;
        detected_version: string | null;
        env_vars: string[];
        missing_hint: string;
        smoke_status: string;
      }>;
    }>("/api/engines/diagnose"),
  listOpvSolvents: () =>
    requestJson<{ ok: boolean; items: SolventSpec[] }>("/api/opv/solvents"),
  batchIngestOpv: (jsonl: string, ssot_out_dir?: string) =>
    requestJson<{ ok: boolean; report: OpvBatchIngestReport }>("/api/opv/batch_ingest", {
      method: "POST",
      body: JSON.stringify({ jsonl, ssot_out_dir }),
    }),
  buildEvapSlab3D: (params: {
    donor_count: number;
    acceptor_count?: number;
    acceptor_xyz?: string;
    acceptor_preset?: string;
    acceptor_name?: string;
    guest_count?: number;
    guest_xyz?: string;
    guest_name?: string;
    solvent_id?: string;
    solvent_count?: number;
    additive_id?: string;
    additive_count?: number;
    target_density_g_cm3?: number;
    vacuum_gap_ang?: number;
  }) =>
    requestJson<{ ok: boolean; report: SlabBuildReport; document: DocumentSummary }>(
      "/api/opv/build_evap_slab_3d",
      {
        method: "POST",
        body: JSON.stringify(params),
      }
    ),
  refineItp: (itp_text: string, qc_couplings: OpvQcCouplingsV1, target_net_charge = 0) =>
    requestJson<{ ok: boolean; result: ItpRefinementReport }>("/api/opv/refine_itp", {
      method: "POST",
      body: JSON.stringify({ itp_text, qc_couplings, target_net_charge }),
    }),
  verifyEngine: (engine_id: string) =>
    requestJson<{
      ok: boolean;
      diagnostic: {
        id: string;
        name: string;
        available: boolean;
        executable_path: string | null;
        detected_version: string | null;
        env_vars: string[];
        missing_hint: string;
        smoke_status: string;
      };
    }>("/api/engines/verify", {
      method: "POST",
      body: JSON.stringify({ engine_id }),
    }),
};


export interface OpvLakeStatus {
  configured: boolean;
  mode: string;
  hub_molecules: number;
  screening_ready: boolean;
  screening_meta: Record<string, unknown> | null;
}

export interface OpvLakeMoleculeSummary {
  mol_id: string;
  name: string;
  aliases: string[];
  inchikey: string;
  role: string;
  is_polymer: boolean;
  polymer_class: string;
  formula: string;
  mw: number | null;
  heavy_atoms: number;
  confidence_tier: string;
  smiles: string;
  repeat_unit_smiles: string;
  has_xyz_3d: boolean;
  opv_v1_relpath: string;
  l3_xtb?: {
    HOMO_eV?: number | null;
    LUMO_eV?: number | null;
    gap_eV?: number | null;
    dipole_D?: number | null;
  };
  device_count: number;
  doi_count: number;
  best_pce_pct: number | null;
  median_pce_pct: number | null;
  best_doi: string;
}

export interface OpvLakeSearchResult {
  configured: boolean;
  mode: string;
  total_hub: number;
  matched: number;
  items: OpvLakeMoleculeSummary[];
}

export interface OpvLakePredictionInterval {
  point: number;
  conformal_90_low: number;
  conformal_90_high: number;
  half_width: number;
}

export interface OpvLakeScreeningResult {
  schema: string;
  query: Record<string, unknown>;
  predictions: {
    PCE_pct: OpvLakePredictionInterval;
    Voc_V: OpvLakePredictionInterval;
    Jsc_mA_cm2: OpvLakePredictionInterval;
    FF_pct: OpvLakePredictionInterval;
    PCE_physics_reconstructed_pct: number;
  };
  delta_pce_ranking: {
    available: boolean;
    baseline: string;
    baseline_pred_pce_pct?: number;
    delta_pce_est_pp?: number;
    win_probability_vs_baseline?: number;
    verdict?: string;
    error?: string;
  };
  applicability_domain: {
    status: string;
    max_tanimoto_donor: number;
    max_tanimoto_acceptor: number;
    max_tanimoto_pair: number;
  };
  literature_neighbors: Array<{
    tanimoto_pair: number;
    doi: string;
    year: number | null;
    journal: string;
    system_type: string;
    donor: string;
    acceptor: string;
    third_comp: string;
    PCE_pct: number | null;
    Voc_V: number | null;
    Jsc_mA_cm2: number | null;
    FF_pct: number | null;
  }>;
}
