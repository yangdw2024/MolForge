import { describe, expect, it } from "vitest";
import {
  ATOM_STRIDE_BYTES,
  BOND_STRIDE_BYTES,
  UNIFORM_BUFFER_BYTES,
  computeBoundingSphere,
  estimateSceneVramBytes,
  packAtomInstances,
  packBondInstances,
  sanitizeFinite,
} from "../src/engine/instancePacking";
import {
  buildOrbitalSurfaceMeshes,
  extractMarchingTetrahedra,
  type GaussianCubeData,
} from "../src/engine/cubeIsosurface";
import type { BinaryMoleculeData } from "../src/types/studio";

function makeMoleculeData(opts: {
  numAtoms: number;
  numBonds: number;
  coords?: Float32Array;
  atomicNumbers?: Uint8Array;
}): BinaryMoleculeData {
  const { numAtoms, numBonds } = opts;
  const coords = opts.coords ?? new Float32Array(numAtoms * 3);
  const atomicNumbers = opts.atomicNumbers ?? new Uint8Array(numAtoms);
  const vdwRadii = new Float32Array(numAtoms).fill(1.7);
  const atomRgba = new Uint8Array(numAtoms * 4).fill(200);
  const bondPairs = new Uint32Array(numBonds * 2);
  const bondOrders = new Uint8Array(numBonds).fill(1);
  return {
    numAtoms,
    numBonds,
    revision: 0,
    coords,
    atomicNumbers,
    vdwRadii,
    atomRgba,
    bondPairs,
    bondOrders,
    hasCell: false,
    center: [0, 0, 0],
    boundingRadius: 4.0,
  };
}

function makeCube(
  n: number,
  fill: (i: number, j: number, k: number, x: number, y: number, z: number) => number
): GaussianCubeData {
  const values = new Float32Array(n * n * n);
  const step = 16 / (n - 1);
  const origin: [number, number, number] = [-8, -8, -8];
  let minVal = Infinity;
  let maxVal = -Infinity;
  for (let i = 0; i < n; i++) {
    for (let j = 0; j < n; j++) {
      for (let k = 0; k < n; k++) {
        const x = origin[0] + i * step;
        const y = origin[1] + j * step;
        const z = origin[2] + k * step;
        const v = fill(i, j, k, x, y, z);
        values[(i * n + j) * n + k] = v;
        if (v < minVal) minVal = v;
        if (v > maxVal) maxVal = v;
      }
    }
  }
  return {
    comment1: "",
    comment2: "",
    dims: [n, n, n],
    originAngstrom: origin,
    axesAngstrom: [
      [step, 0, 0],
      [0, step, 0],
      [0, 0, step],
    ],
    atoms: [],
    values,
    minVal,
    maxVal,
  };
}

describe("WebGPU instance packing (no GPU device)", () => {
  it("packs 5,000 atoms + 6,000 bonds into aligned finite buffers with an exact VRAM estimate", () => {
    const numAtoms = 5000;
    const numBonds = 6000;
    const coords = new Float32Array(numAtoms * 3);
    const atomicNumbers = new Uint8Array(numAtoms).fill(6);
    for (let i = 0; i < numAtoms; i++) {
      coords[i * 3] = (i % 10) - 4.5;
      coords[i * 3 + 1] = (Math.floor(i / 10) % 10) - 4.5;
      coords[i * 3 + 2] = Math.floor(i / 100);
    }
    const data = makeMoleculeData({ numAtoms, numBonds, coords, atomicNumbers });
    for (let b = 0; b < numBonds; b++) {
      data.bondPairs[b * 2] = b % numAtoms;
      data.bondPairs[b * 2 + 1] = (b + 1) % numAtoms;
    }

    const t0 = performance.now();
    const atoms = packAtomInstances(data, {
      mode: "ball_stick",
      atomScale: 1,
      bondScale: 1,
      showHydrogens: true,
      selected: new Set([0, 1, 2]),
    });
    const bonds = packBondInstances(data, { mode: "ball_stick", showHydrogens: true });
    const packMs = performance.now() - t0;

    expect(atoms.atomData.length).toBe(numAtoms * 8);
    expect(atoms.atomData.byteLength).toBe(numAtoms * ATOM_STRIDE_BYTES);
    expect(atoms.atomData.byteLength % ATOM_STRIDE_BYTES).toBe(0);
    expect(atoms.effectiveRadii.length).toBe(numAtoms);

    expect(bonds.bondData).not.toBeNull();
    expect(bonds.validBonds).toBe(numBonds);
    const bondData = bonds.bondData;
    if (!bondData) throw new Error("expected packed bond data");
    expect(bondData.byteLength).toBe(numBonds * BOND_STRIDE_BYTES);
    expect(bondData.byteLength % BOND_STRIDE_BYTES).toBe(0);

    for (let i = 0; i < atoms.atomData.length; i++) {
      expect(Number.isFinite(atoms.atomData[i])).toBe(true);
    }
    for (let i = 0; i < bondData.length; i++) {
      expect(Number.isFinite(bondData[i])).toBe(true);
    }

    const bounds = computeBoundingSphere(coords, numAtoms);
    expect(bounds.min[0]).toBeCloseTo(-4.5, 5);
    expect(bounds.min[1]).toBeCloseTo(-4.5, 5);
    expect(bounds.min[2]).toBeCloseTo(0, 5);
    expect(bounds.max[0]).toBeCloseTo(4.5, 5);
    expect(bounds.max[1]).toBeCloseTo(4.5, 5);
    expect(bounds.max[2]).toBeCloseTo(49, 5);
    expect(bounds.center[0]).toBeCloseTo(0, 5);
    expect(bounds.center[1]).toBeCloseTo(0, 5);
    expect(bounds.center[2]).toBeCloseTo(24.5, 5);
    expect(bounds.radius).toBeCloseTo(Math.max(2.2, 0.5 * Math.hypot(9, 9, 49)), 5);

    const budget = estimateSceneVramBytes({
      atomCount: numAtoms,
      bondCount: bonds.validBonds,
      cellVertexCount: 0,
      surfaceVertexBytes: 0,
    });
    expect(budget.atomBufferBytes).toBe(numAtoms * ATOM_STRIDE_BYTES);
    expect(budget.bondBufferBytes).toBe(numBonds * BOND_STRIDE_BYTES);
    expect(budget.cellBufferBytes).toBe(0);
    expect(budget.surfaceBufferBytes).toBe(0);
    expect(budget.uniformBufferBytes).toBe(UNIFORM_BUFFER_BYTES);
    expect(budget.totalBytes).toBe(
      numAtoms * ATOM_STRIDE_BYTES + numBonds * BOND_STRIDE_BYTES + UNIFORM_BUFFER_BYTES
    );

    expect(packMs).toBeLessThan(2000);
  });

  it("sanitizes NaN/±Infinity coordinates in buffers and skips them in the bounding sphere", () => {
    const coords = new Float32Array(9);
    coords[0] = NaN;
    coords[1] = Infinity;
    coords[2] = -Infinity;
    coords[3] = 1;
    coords[4] = 2;
    coords[5] = 3;
    coords[6] = 4;
    coords[7] = 5;
    coords[8] = 6;
    const data = makeMoleculeData({ numAtoms: 3, numBonds: 0, coords });
    const atoms = packAtomInstances(data, {
      mode: "ball_stick",
      atomScale: 1,
      bondScale: 1,
      showHydrogens: true,
      selected: new Set(),
    });
    expect(atoms.atomData[0]).toBe(0);
    expect(atoms.atomData[1]).toBe(0);
    expect(atoms.atomData[2]).toBe(0);
    for (let i = 0; i < atoms.atomData.length; i++) {
      expect(Number.isFinite(atoms.atomData[i])).toBe(true);
    }

    const bounds = computeBoundingSphere(coords, 3);
    expect(bounds.min[0]).toBeCloseTo(1, 5);
    expect(bounds.min[1]).toBeCloseTo(2, 5);
    expect(bounds.min[2]).toBeCloseTo(3, 5);
    expect(bounds.max[0]).toBeCloseTo(4, 5);
    expect(bounds.max[1]).toBeCloseTo(5, 5);
    expect(bounds.max[2]).toBeCloseTo(6, 5);
    expect(bounds.center[0]).toBeCloseTo(2.5, 5);
    expect(bounds.center[1]).toBeCloseTo(3.5, 5);
    expect(bounds.center[2]).toBeCloseTo(4.5, 5);
  });

  it("handles zero-atom and single-atom scenes without crashing", () => {
    const empty = makeMoleculeData({ numAtoms: 0, numBonds: 0 });
    const emptyAtoms = packAtomInstances(empty, {
      mode: "ball_stick",
      atomScale: 1,
      bondScale: 1,
      showHydrogens: true,
      selected: new Set(),
    });
    expect(emptyAtoms.atomData.length).toBe(0);
    const emptyBounds = computeBoundingSphere(empty.coords, 0);
    expect(emptyBounds.radius).toBe(4.0);
    expect(emptyBounds.center).toEqual([0, 0, 0]);

    const single = makeMoleculeData({ numAtoms: 1, numBonds: 0 });
    const singleAtoms = packAtomInstances(single, {
      mode: "ball_stick",
      atomScale: 1,
      bondScale: 1,
      showHydrogens: true,
      selected: new Set(),
    });
    expect(singleAtoms.atomData.length).toBe(8);
    for (let i = 0; i < singleAtoms.atomData.length; i++) {
      expect(Number.isFinite(singleAtoms.atomData[i])).toBe(true);
    }
  });

  it("sanitizeFinite replaces NaN and ±Infinity with a finite fallback", () => {
    expect(sanitizeFinite(NaN)).toBe(0);
    expect(sanitizeFinite(Infinity)).toBe(0);
    expect(sanitizeFinite(-Infinity)).toBe(0);
    expect(sanitizeFinite(3.5)).toBe(3.5);
    expect(sanitizeFinite(NaN, 7)).toBe(7);
  });
});

describe("cube isosurface numerical stability", () => {
  it("extracts finite unit-normal vertices from a 32^3 synthetic Gaussian orbital with symmetric ± lobes", () => {
    const n = 32;
    const cube = makeCube(n, (_i, _j, _k, x, y, z) => {
      const r2 = x * x + y * y + z * z;
      return x * Math.exp(-r2 / (2 * 2));
    });
    const meshes = buildOrbitalSurfaceMeshes(cube, 0.08, 0.8);
    expect(meshes.length).toBe(2);
    const pos = meshes.find((m) => m.name === "MO (+)");
    const neg = meshes.find((m) => m.name === "MO (-)");
    expect(pos).toBeDefined();
    expect(neg).toBeDefined();
    if (!pos || !neg) throw new Error("missing orbital lobes");

    expect(pos.vertexCount).toBeGreaterThan(0);
    expect(neg.vertexCount).toBeGreaterThan(0);

    for (const m of [pos, neg]) {
      expect(m.vertices.length).toBe(m.vertexCount * 10);
      expect(m.worldPoints.length).toBe(m.vertexCount * 3);
      for (let i = 0; i < m.vertices.length; i++) {
        expect(Number.isFinite(m.vertices[i])).toBe(true);
      }
      for (let v = 0; v < m.vertexCount; v++) {
        const nx = m.vertices[v * 10 + 3];
        const ny = m.vertices[v * 10 + 4];
        const nz = m.vertices[v * 10 + 5];
        expect(Math.hypot(nx, ny, nz)).toBeCloseTo(1, 3);
      }
    }

    expect(pos.vertexCount).toBe(neg.vertexCount);
    let posX = 0;
    let negX = 0;
    for (let v = 0; v < pos.vertexCount; v++) {
      posX += pos.worldPoints[v * 3];
      negX += neg.worldPoints[v * 3];
    }
    const posCx = posX / pos.vertexCount;
    const negCx = negX / neg.vertexCount;
    expect(posCx).toBeGreaterThan(0);
    expect(negCx).toBeLessThan(0);
    expect(Math.abs(posCx + negCx)).toBeLessThan(0.75);
  });

  it("returns empty meshes for constant fields, out-of-range isovalues, and empty grids", () => {
    const constant = makeCube(8, () => 0.5);
    const atIso = extractMarchingTetrahedra(constant, 0.1, 0.8, () => [1, 0, 0], "const");
    expect(atIso.vertexCount).toBe(0);

    const high = extractMarchingTetrahedra(constant, 1e9, 0.8, () => [1, 0, 0], "high");
    expect(high.vertexCount).toBe(0);
    const low = extractMarchingTetrahedra(constant, -1e9, 0.8, () => [1, 0, 0], "low");
    expect(low.vertexCount).toBe(0);

    const emptyGrid: GaussianCubeData = {
      comment1: "",
      comment2: "",
      dims: [0, 0, 0],
      originAngstrom: [0, 0, 0],
      axesAngstrom: [
        [1, 0, 0],
        [0, 1, 0],
        [0, 0, 1],
      ],
      atoms: [],
      values: new Float32Array(0),
      minVal: 0,
      maxVal: 0,
    };
    const eg = extractMarchingTetrahedra(emptyGrid, 0.1, 0.8, () => [1, 0, 0], "empty");
    expect(eg.vertexCount).toBe(0);
  });

  it("never emits non-finite vertices when voxel values contain NaN", () => {
    const withNan = makeCube(8, (_i, _j, _k, x) => x);
    withNan.values[10] = NaN;
    const mesh = extractMarchingTetrahedra(withNan, 0.0, 0.8, () => [1, 0, 0], "nan");
    expect(mesh.vertexCount).toBeGreaterThan(0);
    for (let i = 0; i < mesh.vertices.length; i++) {
      expect(Number.isFinite(mesh.vertices[i])).toBe(true);
    }
  });
});
