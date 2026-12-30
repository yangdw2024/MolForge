// Pure, GPU-device-free instance packing, coordinate sanitization, bounding-sphere
// and VRAM budget helpers. These hold the single source of truth for the instance
// buffer layouts consumed by the WGSL shaders (SPHERE_WGSL / CYLINDER_WGSL) and are
// shared by the WebGPU render pipeline and the deterministic Vitest benchmark suite.

import type { BinaryMoleculeData, RepresentationMode } from "../types/studio";

export const ATOM_INSTANCE_FLOATS = 8;
export const BOND_INSTANCE_FLOATS = 16;
export const ATOM_STRIDE_BYTES = ATOM_INSTANCE_FLOATS * 4; // 32 bytes / atom instance
export const BOND_STRIDE_BYTES = BOND_INSTANCE_FLOATS * 4; // 64 bytes / bond instance
export const UNIFORM_BUFFER_BYTES = 256;

export interface AtomPackOptions {
  mode: RepresentationMode;
  atomScale: number;
  bondScale: number;
  showHydrogens: boolean;
  selected: ReadonlySet<number>;
}

export interface AtomPackResult {
  atomData: Float32Array;
  effectiveRadii: Float32Array;
}

export interface BondPackOptions {
  mode: RepresentationMode;
  showHydrogens: boolean;
}

export interface BondPackResult {
  bondData: Float32Array | null;
  validBonds: number;
}

export interface BoundingSphere {
  center: [number, number, number];
  radius: number;
  min: [number, number, number];
  max: [number, number, number];
}

export interface GpuMemoryBudget {
  atomBufferBytes: number;
  bondBufferBytes: number;
  cellBufferBytes: number;
  surfaceBufferBytes: number;
  uniformBufferBytes: number;
  totalBytes: number;
}

/** Replace any non-finite value with a finite fallback so a single malformed
 *  coordinate can never poison a Float32 GPU buffer. */
export function sanitizeFinite(value: number, fallback = 0): number {
  return Number.isFinite(value) ? value : fallback;
}

/** Pack per-atom instances: `[x, y, z, radius, r, g, b, selected|alpha]` (8 floats). */
export function packAtomInstances(data: BinaryMoleculeData, opts: AtomPackOptions): AtomPackResult {
  const { numAtoms, coords, atomicNumbers, vdwRadii, atomRgba } = data;
  const { mode, atomScale, bondScale, showHydrogens, selected } = opts;
  const massive = numAtoms > 2500;
  const effectiveRadii = new Float32Array(numAtoms);
  const atomData = new Float32Array(numAtoms * ATOM_INSTANCE_FLOATS);

  for (let i = 0; i < numAtoms; i++) {
    const z = atomicNumbers[i];
    let r = 0;
    if (showHydrogens || z !== 1) {
      if (mode === "cpk") {
        r = vdwRadii[i] * atomScale;
      } else if (mode === "licorice") {
        r = 0.16;
      } else if (mode === "stick") {
        r = 0.165 * bondScale;
      } else if (mode === "wireframe") {
        r = massive ? 0.0 : vdwRadii[i] * 0.04 * atomScale;
      } else {
        r = vdwRadii[i] * 0.25 * atomScale;
      }
    }
    const radius = sanitizeFinite(r);
    effectiveRadii[i] = radius;

    const base = i * ATOM_INSTANCE_FLOATS;
    atomData[base] = sanitizeFinite(coords[i * 3]);
    atomData[base + 1] = sanitizeFinite(coords[i * 3 + 1]);
    atomData[base + 2] = sanitizeFinite(coords[i * 3 + 2]);
    atomData[base + 3] = radius;
    atomData[base + 4] = atomRgba[i * 4] / 255;
    atomData[base + 5] = atomRgba[i * 4 + 1] / 255;
    atomData[base + 6] = atomRgba[i * 4 + 2] / 255;
    atomData[base + 7] = selected.has(i) ? 2.0 : atomRgba[i * 4 + 3] / 255;
  }

  return { atomData, effectiveRadii };
}

/** Pack per-bond instances: `[ax, ay, az, 0, bx, by, bz, 0, rA, gA, bA, 1, rB, gB, bB, 1]` (16 floats). */
export function packBondInstances(data: BinaryMoleculeData, opts: BondPackOptions): BondPackResult {
  const { mode, showHydrogens } = opts;
  const { numBonds, coords, atomicNumbers, atomRgba, bondPairs } = data;
  const showBonds = mode !== "cpk" && numBonds > 0;
  if (!showBonds) {
    return { bondData: null, validBonds: 0 };
  }

  const bondData = new Float32Array(numBonds * BOND_INSTANCE_FLOATS);
  let validBonds = 0;
  for (let b = 0; b < numBonds; b++) {
    const i = bondPairs[b * 2];
    const j = bondPairs[b * 2 + 1];
    if (!showHydrogens && (atomicNumbers[i] === 1 || atomicNumbers[j] === 1)) continue;

    const base = validBonds * BOND_INSTANCE_FLOATS;
    bondData[base] = sanitizeFinite(coords[i * 3]);
    bondData[base + 1] = sanitizeFinite(coords[i * 3 + 1]);
    bondData[base + 2] = sanitizeFinite(coords[i * 3 + 2]);
    bondData[base + 3] = 0;
    bondData[base + 4] = sanitizeFinite(coords[j * 3]);
    bondData[base + 5] = sanitizeFinite(coords[j * 3 + 1]);
    bondData[base + 6] = sanitizeFinite(coords[j * 3 + 2]);
    bondData[base + 7] = 0;
    bondData[base + 8] = atomRgba[i * 4] / 255;
    bondData[base + 9] = atomRgba[i * 4 + 1] / 255;
    bondData[base + 10] = atomRgba[i * 4 + 2] / 255;
    bondData[base + 11] = 1;
    bondData[base + 12] = atomRgba[j * 4] / 255;
    bondData[base + 13] = atomRgba[j * 4 + 1] / 255;
    bondData[base + 14] = atomRgba[j * 4 + 2] / 255;
    bondData[base + 15] = 1;
    validBonds++;
  }

  return { bondData, validBonds };
}

/** Compute a finite bounding sphere over sanitized coordinates. Non-finite
 *  coordinates are skipped (not biased into the box); optional periodic-cell
 *  corners are included when both `boxOrigin` and `cellMatrix` are supplied. */
export function computeBoundingSphere(
  coords: Float32Array,
  numAtoms: number,
  boxOrigin?: Float32Array,
  cellMatrix?: Float32Array
): BoundingSphere {
  let minX = Infinity;
  let minY = Infinity;
  let minZ = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let maxZ = -Infinity;
  let hasFinite = false;

  const include = (x: number, y: number, z: number) => {
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(z)) return;
    hasFinite = true;
    if (x < minX) minX = x;
    if (y < minY) minY = y;
    if (z < minZ) minZ = z;
    if (x > maxX) maxX = x;
    if (y > maxY) maxY = y;
    if (z > maxZ) maxZ = z;
  };

  for (let i = 0; i < numAtoms; i++) {
    include(coords[i * 3], coords[i * 3 + 1], coords[i * 3 + 2]);
  }

  if (boxOrigin && cellMatrix) {
    const ox = boxOrigin[0];
    const oy = boxOrigin[1];
    const oz = boxOrigin[2];
    for (let mask = 0; mask < 8; mask++) {
      const a = mask & 1 ? 1 : 0;
      const b = mask & 2 ? 1 : 0;
      const c = mask & 4 ? 1 : 0;
      include(
        ox + a * cellMatrix[0] + b * cellMatrix[3] + c * cellMatrix[6],
        oy + a * cellMatrix[1] + b * cellMatrix[4] + c * cellMatrix[7],
        oz + a * cellMatrix[2] + b * cellMatrix[5] + c * cellMatrix[8]
      );
    }
  }

  if (!hasFinite) {
    return { center: [0, 0, 0], radius: 4.0, min: [0, 0, 0], max: [0, 0, 0] };
  }

  const cx = 0.5 * (minX + maxX);
  const cy = 0.5 * (minY + maxY);
  const cz = 0.5 * (minZ + maxZ);
  const dx = maxX - minX;
  const dy = maxY - minY;
  const dz = maxZ - minZ;
  const radius = Math.max(2.2, 0.5 * Math.hypot(dx, dy, dz));

  return {
    center: [cx, cy, cz],
    radius,
    min: [minX, minY, minZ],
    max: [maxX, maxY, maxZ],
  };
}

/** Estimate GPU buffer footprint from the real instance layout (no device access). */
export function estimateSceneVramBytes(input: {
  atomCount: number;
  bondCount: number;
  cellVertexCount: number;
  surfaceVertexBytes: number;
}): GpuMemoryBudget {
  const atomBufferBytes =
    input.atomCount > 0 ? Math.max(ATOM_STRIDE_BYTES, input.atomCount * ATOM_STRIDE_BYTES) : 0;
  const bondBufferBytes =
    input.bondCount > 0 ? Math.max(BOND_STRIDE_BYTES, input.bondCount * BOND_STRIDE_BYTES) : 0;
  const cellBufferBytes = input.cellVertexCount > 0 ? input.cellVertexCount * 3 * 4 : 0;
  const surfaceBufferBytes = Math.max(0, input.surfaceVertexBytes);
  const uniformBufferBytes = UNIFORM_BUFFER_BYTES;
  const totalBytes =
    atomBufferBytes + bondBufferBytes + cellBufferBytes + surfaceBufferBytes + uniformBufferBytes;

  return {
    atomBufferBytes,
    bondBufferBytes,
    cellBufferBytes,
    surfaceBufferBytes,
    uniformBufferBytes,
    totalBytes,
  };
}
