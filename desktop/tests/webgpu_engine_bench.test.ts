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
  ADAPTIVE_STRIDE_VOXEL_THRESHOLD,
  BOHR_TO_ANGSTROM,
  MAX_CUBE_VOXELS,
  buildEspSurfaceMesh,
  buildOrbitalSurfaceMeshes,
  computeAdaptiveStride,
  extractMarchingTetrahedra,
  parseGaussianCube,
  sampleCubeTrilinear,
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

function makeGridCube(
  dims: [number, number, number],
  origin: [number, number, number],
  steps: [number, number, number],
  fill: (i: number, j: number, k: number, x: number, y: number, z: number) => number
): GaussianCubeData {
  const [nx, ny, nz] = dims;
  const [sx, sy, sz] = steps;
  const values = new Float32Array(nx * ny * nz);
  let minVal = Infinity;
  let maxVal = -Infinity;
  for (let i = 0; i < nx; i++) {
    for (let j = 0; j < ny; j++) {
      for (let k = 0; k < nz; k++) {
        const x = origin[0] + i * sx;
        const y = origin[1] + j * sy;
        const z = origin[2] + k * sz;
        const v = fill(i, j, k, x, y, z);
        values[(i * ny + j) * nz + k] = v;
        if (v < minVal) minVal = v;
        if (v > maxVal) maxVal = v;
      }
    }
  }
  return {
    comment1: "",
    comment2: "",
    dims,
    originAngstrom: origin,
    axesAngstrom: [
      [sx, 0, 0],
      [0, sy, 0],
      [0, 0, sz],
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

describe("adaptive stride, physical-space gradients & anisotropic fidelity", () => {
  it("128^3 Gaussian sphere (>1.5M voxels) degrades to stride=2 with finite, radial-accurate unit normals", () => {
    const n = 128;
    const totalVoxels = n * n * n;
    expect(totalVoxels).toBe(2_097_152);
    expect(totalVoxels).toBeGreaterThan(ADAPTIVE_STRIDE_VOXEL_THRESHOLD);
    expect(computeAdaptiveStride([n, n, n])).toBe(2);
    expect(computeAdaptiveStride([0, 8, 8])).toBe(1);
    expect(computeAdaptiveStride([32, 32, 32])).toBe(1);

    const sigma = 2.0;
    const iso = 0.25;
    const R = sigma * Math.sqrt(-2 * Math.log(iso));
    const origin: [number, number, number] = [-6, -6, -6];
    const step = 12 / (n - 1);
    const cube = makeGridCube([n, n, n], origin, [step, step, step], (_i, _j, _k, x, y, z) => {
      const r2 = x * x + y * y + z * z;
      return Math.exp(-r2 / (2 * sigma * sigma));
    });

    const mesh = extractMarchingTetrahedra(cube, iso, 0.8, () => [1, 0, 0], "sphere128");
    expect(mesh.stride).toBe(2);
    expect(mesh.gridDims).toEqual([n, n, n]);
    expect(mesh.vertexCount % 3).toBe(0);
    expect(mesh.triangleCount).toBe(mesh.vertexCount / 3);
    expect(mesh.vertexCount).toBeGreaterThan(0);

    const v = mesh.vertices;
    for (let i = 0; i < v.length; i++) {
      expect(Number.isFinite(v[i])).toBe(true);
    }

    let radialErrSum = 0;
    let dotSum = 0;
    let count = 0;
    for (let p = 0; p < mesh.vertexCount; p++) {
      const x = v[p * 10];
      const y = v[p * 10 + 1];
      const z = v[p * 10 + 2];
      const nx = v[p * 10 + 3];
      const ny = v[p * 10 + 4];
      const nz = v[p * 10 + 5];
      const nLen = Math.hypot(nx, ny, nz);
      expect(Math.abs(nLen - 1)).toBeLessThan(1e-3);
      const r = Math.hypot(x, y, z);
      radialErrSum += Math.abs(r - R);
      const rHat = r > 1e-12 ? [x / r, y / r, z / r] : [0, 0, 1];
      dotSum += Math.abs(nx * rHat[0] + ny * rHat[1] + nz * rHat[2]);
      count++;
    }
    expect(count).toBeGreaterThan(0);
    expect(radialErrSum / count).toBeLessThan(step);
    expect(dotSum / count).toBeGreaterThan(0.98);

    const budget = estimateSceneVramBytes({
      atomCount: 0,
      bondCount: 0,
      cellVertexCount: 0,
      surfaceVertexBytes: mesh.vertices.byteLength,
    });
    expect(Number.isFinite(budget.totalBytes)).toBe(true);
    expect(budget.totalBytes).toBeGreaterThan(0);
    expect(budget.surfaceBufferBytes).toBe(mesh.vertices.byteLength);
  }, 30000);

  it("maps physical-space normals correctly on a strongly anisotropic orthogonal grid", () => {
    const dims: [number, number, number] = [33, 17, 9];
    const origin: [number, number, number] = [-4, -4, -4];
    const steps: [number, number, number] = [0.25, 0.5, 1.0];
    const cube = makeGridCube(dims, origin, steps, (_i, _j, _k, x, y, z) => -(x * x + y * y + z * z));
    const mesh = extractMarchingTetrahedra(cube, -4.0, 0.8, () => [1, 0, 0], "aniso-sphere");
    expect(mesh.vertexCount).toBeGreaterThan(0);

    const v = mesh.vertices;
    let dotSum = 0;
    let count = 0;
    for (let p = 0; p < mesh.vertexCount; p++) {
      const x = v[p * 10];
      const y = v[p * 10 + 1];
      const z = v[p * 10 + 2];
      const nx = v[p * 10 + 3];
      const ny = v[p * 10 + 4];
      const nz = v[p * 10 + 5];
      const nLen = Math.hypot(nx, ny, nz);
      expect(Math.abs(nLen - 1)).toBeLessThan(1e-3);
      const r = Math.hypot(x, y, z);
      if (r < 1e-12) continue;
      dotSum += Math.abs((nx * x + ny * y + nz * z) / r);
      count++;
    }
    expect(count).toBeGreaterThan(0);
    expect(dotSum / count).toBeGreaterThan(0.99);
  });

  it("explicit stride override halves vertex count with controlled bounding-box drift on a 32^3 orbital", () => {
    const n = 32;
    const cube = makeCube(n, (_i, _j, _k, x, y, z) => {
      const r2 = x * x + y * y + z * z;
      return x * Math.exp(-r2 / (2 * 2));
    });
    const iso = 0.08;
    const stride1 = extractMarchingTetrahedra(cube, iso, 0.8, () => [1, 0, 0], "s1", { stride: 1 });
    const stride2 = extractMarchingTetrahedra(cube, iso, 0.8, () => [1, 0, 0], "s2", { stride: 2 });

    expect(stride1.stride).toBe(1);
    expect(stride2.stride).toBe(2);
    expect(stride1.vertexCount).toBeGreaterThan(0);
    expect(stride2.vertexCount).toBeGreaterThan(0);
    expect(stride2.vertexCount).toBeLessThan(stride1.vertexCount * 0.5);

    const bounds = (m: ReturnType<typeof extractMarchingTetrahedra>) => {
      let cx = 0;
      let cy = 0;
      let cz = 0;
      let minX = Infinity;
      let minY = Infinity;
      let minZ = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      let maxZ = -Infinity;
      for (let p = 0; p < m.vertexCount; p++) {
        const x = m.worldPoints[p * 3];
        const y = m.worldPoints[p * 3 + 1];
        const z = m.worldPoints[p * 3 + 2];
        cx += x;
        cy += y;
        cz += z;
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (z < minZ) minZ = z;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
        if (z > maxZ) maxZ = z;
      }
      cx /= m.vertexCount;
      cy /= m.vertexCount;
      cz /= m.vertexCount;
      const radius = 0.5 * Math.hypot(maxX - minX, maxY - minY, maxZ - minZ);
      return { center: [cx, cy, cz] as [number, number, number], radius };
    };

    const b1 = bounds(stride1);
    const b2 = bounds(stride2);
    expect(
      Math.hypot(b2.center[0] - b1.center[0], b2.center[1] - b1.center[1], b2.center[2] - b1.center[2])
    ).toBeLessThan(1.0);
    expect(Math.abs(b2.radius - b1.radius)).toBeLessThan(1.0);
  });
});

/** Serialize a Gaussian `.cub` file with arbitrary (including oblique/triclinic) basis vectors. */
function serializeGaussianCubeText(opts: {
  dims: [number, number, number];
  originAngstrom: [number, number, number];
  axesAngstrom: [[number, number, number], [number, number, number], [number, number, number]];
  atoms: Array<{ z: number; charge: number; posAngstrom: [number, number, number] }>;
  moIndex?: number;
  angstromAxisCounts?: boolean;
  fieldFn: (x: number, y: number, z: number) => number;
}): string {
  const { dims, originAngstrom, axesAngstrom, atoms, moIndex, angstromAxisCounts, fieldFn } = opts;
  const [nx, ny, nz] = dims;
  const nAtomHeader = moIndex !== undefined ? -atoms.length : atoms.length;
  const lines: string[] = [
    "MolForge Synthetic Triclinic Cube",
    "Generated for end-to-end A^{-T} and ESP trilinear verification",
    `${nAtomHeader} ${(originAngstrom[0] / BOHR_TO_ANGSTROM).toFixed(6)} ${(originAngstrom[1] / BOHR_TO_ANGSTROM).toFixed(6)} ${(originAngstrom[2] / BOHR_TO_ANGSTROM).toFixed(6)}`,
  ];

  for (let a = 0; a < 3; a++) {
    const count = angstromAxisCounts ? -dims[a] : dims[a];
    const div = angstromAxisCounts ? 1.0 : BOHR_TO_ANGSTROM;
    lines.push(
      `${count} ${(axesAngstrom[a][0] / div).toFixed(6)} ${(axesAngstrom[a][1] / div).toFixed(6)} ${(axesAngstrom[a][2] / div).toFixed(6)}`
    );
  }
  for (const at of atoms) {
    lines.push(
      `${at.z} ${at.charge.toFixed(6)} ${(at.posAngstrom[0] / BOHR_TO_ANGSTROM).toFixed(6)} ${(at.posAngstrom[1] / BOHR_TO_ANGSTROM).toFixed(6)} ${(at.posAngstrom[2] / BOHR_TO_ANGSTROM).toFixed(6)}`
    );
  }
  if (moIndex !== undefined) {
    lines.push(`1 ${moIndex}`);
  }

  const [a0, a1, a2] = axesAngstrom;
  for (let i = 0; i < nx; i++) {
    for (let j = 0; j < ny; j++) {
      const row: string[] = [];
      for (let k = 0; k < nz; k++) {
        const x = originAngstrom[0] + i * a0[0] + j * a1[0] + k * a2[0];
        const y = originAngstrom[1] + i * a0[1] + j * a1[1] + k * a2[1];
        const z = originAngstrom[2] + i * a0[2] + j * a1[2] + k * a2[2];
        row.push(fieldFn(x, y, z).toExponential(6));
      }
      lines.push(row.join(" "));
    }
  }
  return lines.join("\n");
}

describe("oblique (triclinic) .cub full parse, trilinear ESP & fail-closed guards", () => {
  const triclinicAxes: [
    [number, number, number],
    [number, number, number],
    [number, number, number],
  ] = [
    [0.42, 0.0, 0.0],
    [0.18, 0.38, 0.0],
    [0.11, 0.14, 0.39],
  ];

  it("parses a triclinic Gaussian .cub with MO header and yields accurate A^{-T} physical-space sphere normals", () => {
    const dims: [number, number, number] = [24, 24, 24];
    const [a0, a1, a2] = triclinicAxes;
    const originAngstrom: [number, number, number] = [
      -0.5 * ((dims[0] - 1) * a0[0] + (dims[1] - 1) * a1[0] + (dims[2] - 1) * a2[0]),
      -0.5 * ((dims[0] - 1) * a0[1] + (dims[1] - 1) * a1[1] + (dims[2] - 1) * a2[1]),
      -0.5 * ((dims[0] - 1) * a0[2] + (dims[1] - 1) * a1[2] + (dims[2] - 1) * a2[2]),
    ];

    const sigma = 1.6;
    const iso = 0.25;
    const expectedR = Math.sqrt(-2 * sigma * sigma * Math.log(iso));

    const cubeText = serializeGaussianCubeText({
      dims,
      originAngstrom,
      axesAngstrom: triclinicAxes,
      atoms: [{ z: 6, charge: 6.0, posAngstrom: [0, 0, 0] }],
      moIndex: 42,
      fieldFn: (x, y, z) => Math.exp(-(x * x + y * y + z * z) / (2 * sigma * sigma)),
    });

    const parsed = parseGaussianCube(cubeText);
    expect(parsed.dims).toEqual(dims);
    expect(parsed.atoms.length).toBe(1);
    expect(parsed.atoms[0].z).toBe(6);
    expect(parsed.axesAngstrom[1][0]).toBeCloseTo(triclinicAxes[1][0], 5);
    expect(parsed.axesAngstrom[2][1]).toBeCloseTo(triclinicAxes[2][1], 5);

    const mesh = extractMarchingTetrahedra(parsed, iso, 0.8, () => [0.2, 0.6, 0.9], "triclinic-sphere");
    expect(mesh.vertexCount).toBeGreaterThan(500);
    expect(mesh.stride).toBe(1);

    let dotSum = 0;
    let radErrSum = 0;
    for (let v = 0; v < mesh.vertexCount; v++) {
      const px = mesh.vertices[v * 10];
      const py = mesh.vertices[v * 10 + 1];
      const pz = mesh.vertices[v * 10 + 2];
      const nxv = mesh.vertices[v * 10 + 3];
      const nyv = mesh.vertices[v * 10 + 4];
      const nzv = mesh.vertices[v * 10 + 5];
      expect(Number.isFinite(px) && Number.isFinite(nxv)).toBe(true);
      expect(Math.hypot(nxv, nyv, nzv)).toBeCloseTo(1, 3);
      const r = Math.hypot(px, py, pz);
      radErrSum += Math.abs(r - expectedR);
      dotSum += Math.abs((px * nxv + py * nyv + pz * nzv) / r);
    }

    expect(radErrSum / mesh.vertexCount).toBeLessThan(0.15);
    expect(dotSum / mesh.vertexCount).toBeGreaterThan(0.99);
  });

  it("samples linear ESP accurately on a triclinic grid including upper faces and maps BWR surface colors", () => {
    const dims: [number, number, number] = [14, 14, 14];
    const [a0, a1, a2] = triclinicAxes;
    const originAngstrom: [number, number, number] = [-2.0, -1.5, -1.2];
    const espFn = (x: number, y: number, z: number) => 0.015 * x - 0.01 * y + 0.02 * z;

    const espText = serializeGaussianCubeText({
      dims,
      originAngstrom,
      axesAngstrom: triclinicAxes,
      atoms: [{ z: 8, charge: 8.0, posAngstrom: [0, 0, 0] }],
      fieldFn: espFn,
    });
    const espCube = parseGaussianCube(espText);

    // Interior oblique point (fi=5.35, fj=7.6, fk=4.25)
    const testCoords: Array<[number, number, number]> = [
      [5.35, 7.6, 4.25],
      [0, 0, 0],
      // Exact upper-boundary corner (verifies clamp fix without 1e-4 bias)
      [dims[0] - 1, dims[1] - 1, dims[2] - 1],
    ];
    for (const [fi, fj, fk] of testCoords) {
      const wx = originAngstrom[0] + fi * a0[0] + fj * a1[0] + fk * a2[0];
      const wy = originAngstrom[1] + fi * a0[1] + fj * a1[1] + fk * a2[1];
      const wz = originAngstrom[2] + fi * a0[2] + fj * a1[2] + fk * a2[2];
      expect(sampleCubeTrilinear(espCube, wx, wy, wz)).toBeCloseTo(espFn(wx, wy, wz), 5);
    }

    // Center of the triclinic box for a density sphere
    const cx = originAngstrom[0] + 6.5 * (a0[0] + a1[0] + a2[0]);
    const cy = originAngstrom[1] + 6.5 * (a0[1] + a1[1] + a2[1]);
    const cz = originAngstrom[2] + 6.5 * (a0[2] + a1[2] + a2[2]);
    const densityText = serializeGaussianCubeText({
      dims,
      originAngstrom,
      axesAngstrom: triclinicAxes,
      atoms: [{ z: 6, charge: 6.0, posAngstrom: [cx, cy, cz] }],
      fieldFn: (x, y, z) => {
        const dx = x - cx;
        const dy = y - cy;
        const dz = z - cz;
        return Math.exp(-(dx * dx + dy * dy + dz * dz) / 2.0);
      },
    });
    const densityCube = parseGaussianCube(densityText);
    const espMesh = buildEspSurfaceMesh(densityCube, espCube, 0.35, -0.05, 0.15, "BWR", 0.75);
    expect(espMesh.vertexCount).toBeGreaterThan(100);
    for (let i = 0; i < espMesh.vertices.length; i++) {
      expect(Number.isFinite(espMesh.vertices[i])).toBe(true);
    }
  });

  it("honors negative Gaussian axis counts as direct Angstrom vectors", () => {
    const text = serializeGaussianCubeText({
      dims: [4, 4, 4],
      originAngstrom: [0, 0, 0],
      axesAngstrom: [
        [0.5, 0, 0],
        [0.1, 0.5, 0],
        [0, 0, 0.5],
      ],
      atoms: [{ z: 1, charge: 1.0, posAngstrom: [0.5, 0.5, 0.5] }],
      angstromAxisCounts: true,
      fieldFn: () => 0.1,
    });
    const cube = parseGaussianCube(text);
    expect(cube.dims).toEqual([4, 4, 4]);
    expect(cube.axesAngstrom[0][0]).toBeCloseTo(0.5, 5);
    expect(cube.axesAngstrom[1][0]).toBeCloseTo(0.1, 5);
  });

  it("fails closed on malformed headers, NaN voxels, excessive DoS grids, and NaN sample queries", () => {
    expect(() => parseGaussianCube("too\nshort")).toThrow();
    expect(() =>
      parseGaussianCube("c1\nc2\n1 0 0 0\n500 1 0 0\n500 0 1 0\n500 0 0 1\n1 1 0 0 0\n0.0")
    ).toThrow(new RegExp(String(MAX_CUBE_VOXELS)));
    expect(() =>
      parseGaussianCube("c1\nc2\n1 0 0 0\n2 1 0 0\n2 0 1 0\n2 0 0 1\n1 1 0 0 0\n0 0 NaN 0 0 0 0 0")
    ).toThrow();
    expect(() =>
      parseGaussianCube("c1\nc2\n-1 0 0 0\n2 1 0 0\n2 0 1 0\n2 0 0 1\n1 1 0 0 0\n2 10 11\n0 0 0 0 0 0 0 0")
    ).toThrow(/N_MO=2/);

    const tiny = parseGaussianCube(
      "c1\nc2\n1 0 0 0\n2 1 0 0\n2 0 1 0\n2 0 0 1\n1 1 0 0 0\n1 2 3 4 5 6 7 8"
    );
    expect(sampleCubeTrilinear(tiny, NaN, 0, 0)).toBe(0);
    expect(sampleCubeTrilinear(tiny, 0, Infinity, 0)).toBe(0);
  });

  it("quantifies 64^3 stride=1 vs stride=2 triangle and VRAM reduction with radial normal fidelity", () => {
    const n = 64;
    const step = 8.0 / (n - 1);
    const cube = makeCube(n, (_i, _j, _k, x, y, z) => Math.exp(-(x * x + y * y + z * z) / 2.5));
    const iso = 0.25;

    const s1 = extractMarchingTetrahedra(cube, iso, 0.85, () => [0.2, 0.5, 0.9], "s1", {
      stride: 1,
    });
    const s2 = extractMarchingTetrahedra(cube, iso, 0.85, () => [0.2, 0.5, 0.9], "s2", {
      stride: 2,
    });

    expect(s1.stride).toBe(1);
    expect(s2.stride).toBe(2);
    expect(s1.triangleCount).toBeGreaterThan(0);
    expect(s2.triangleCount).toBeGreaterThan(0);

    // 2x stride along all 3 axes reduces surface area sampling by ~4x; assert >= 3x savings.
    expect(s1.triangleCount / s2.triangleCount).toBeGreaterThanOrEqual(3.0);

    const vram1 = estimateSceneVramBytes({
      atomCount: 0,
      bondCount: 0,
      cellVertexCount: 0,
      surfaceVertexBytes: s1.vertices.byteLength,
    });
    const vram2 = estimateSceneVramBytes({
      atomCount: 0,
      bondCount: 0,
      cellVertexCount: 0,
      surfaceVertexBytes: s2.vertices.byteLength,
    });
    expect(vram1.surfaceBufferBytes / vram2.surfaceBufferBytes).toBeGreaterThanOrEqual(3.0);

    // Verify stride=2 preserves spherical centroid and radial normal fidelity.
    let cx = 0;
    let cy = 0;
    let cz = 0;
    let dotSum = 0;
    for (let p = 0; p < s2.vertexCount; p++) {
      const x = s2.vertices[p * 10];
      const y = s2.vertices[p * 10 + 1];
      const z = s2.vertices[p * 10 + 2];
      const nx = s2.vertices[p * 10 + 3];
      const ny = s2.vertices[p * 10 + 4];
      const nz = s2.vertices[p * 10 + 5];
      cx += x;
      cy += y;
      cz += z;
      const r = Math.hypot(x, y, z);
      if (r > 1e-12) {
        dotSum += Math.abs((nx * x + ny * y + nz * z) / r);
      }
    }
    cx /= s2.vertexCount;
    cy /= s2.vertexCount;
    cz /= s2.vertexCount;
    expect(Math.hypot(cx, cy, cz)).toBeLessThan(step * 0.5);
    expect(dotSum / s2.vertexCount).toBeGreaterThan(0.99);
  });
});
