import type { Atom2DItem, Bond2DItem, Style2DMetrics } from "../../types/studio";

export interface ScreenPt {
  sx: number;
  sy: number;
}

const DEFAULT_VALENCE: Record<string, number> = {
  B: 3,
  C: 4,
  N: 3,
  O: 2,
  F: 1,
  Si: 4,
  P: 3,
  S: 2,
  Cl: 1,
  Se: 2,
  Br: 1,
  I: 1,
};

/** Compute implicit hydrogen count for heteroatom label rendering (ChemDraw convention). */
export function estimateImplicitH(
  atom: Atom2DItem,
  bonds: Bond2DItem[]
): number {
  const baseV = DEFAULT_VALENCE[atom.symbol];
  if (baseV === undefined) return 0;
  let boSum = 0;
  for (const b of bonds) {
    if (b.i === atom.index || b.j === atom.index) {
      boSum += b.aromatic || b.order === 4 ? 1.5 : Math.max(1, b.order);
    }
  }
  let targetV = baseV;
  if (atom.symbol === "N" && atom.formal_charge > 0) targetV = 4;
  else if (atom.symbol === "N" && atom.formal_charge < 0) targetV = 2;
  else if (atom.symbol === "O" && atom.formal_charge < 0) targetV = 1;
  else if (atom.symbol === "O" && atom.formal_charge > 0) targetV = 3;
  else if (atom.symbol === "C") targetV = Math.max(0, 4 - Math.abs(atom.formal_charge));
  else if (atom.symbol === "S" && boSum > 2) targetV = boSum <= 4 ? 4 : 6;
  else if (atom.symbol === "P" && boSum > 3) targetV = 5;

  const h = Math.round(targetV - boSum);
  return h > 0 ? h : 0;
}

/** Format heteroatom display label (`OH` vs `HO`, `NH2` vs `H2N`). */
export function formatAtomLabel(
  atom: Atom2DItem,
  bonds: Bond2DItem[],
  atoms: Atom2DItem[],
  isSelected: boolean
): { text: string; show: boolean } {
  if (atom.label_override) {
    return { text: atom.label_override, show: true };
  }
  const hasCharge = atom.formal_charge !== 0;
  if (atom.symbol === "C" && !isSelected && !hasCharge && !atom.attachment_point) {
    return { text: "C", show: false };
  }
  if (atom.symbol === "C") {
    return { text: "C", show: true };
  }
  const impH = estimateImplicitH(atom, bonds);
  if (impH <= 0 || atom.symbol === "H") {
    return { text: atom.symbol, show: true };
  }
  // Flip H to left if neighbor(s) lie strictly to the right
  let dxSum = 0;
  let nbCnt = 0;
  for (const b of bonds) {
    const otherIdx = b.i === atom.index ? b.j : b.j === atom.index ? b.i : -1;
    if (otherIdx >= 0 && atoms[otherIdx]) {
      dxSum += atoms[otherIdx].x2 - atom.x2;
      nbCnt += 1;
    }
  }
  const hPart = impH === 1 ? "H" : `H${impH}`;
  const flipLeft = nbCnt === 1 && dxSum > 0.15;
  return {
    text: flipLeft ? `${hPart}${atom.symbol}` : `${atom.symbol}${hPart}`,
    show: true,
  };
}

/** Build a filled wedge polygon SVG points string from p1 (narrow) -> p2 (wide). */
export function wedgePolygonPoints(p1: ScreenPt, p2: ScreenPt, halfWidth: number): string {
  const dx = p2.sx - p1.sx;
  const dy = p2.sy - p1.sy;
  const len = Math.hypot(dx, dy) || 1;
  const nx = (-dy / len) * halfWidth;
  const ny = (dx / len) * halfWidth;
  return `${p1.sx.toFixed(1)},${p1.sy.toFixed(1)} ${(p2.sx + nx).toFixed(1)},${(p2.sy + ny).toFixed(1)} ${(p2.sx - nx).toFixed(1)},${(p2.sy - ny).toFixed(1)}`;
}

/** Build hashed wedge bars from p1 (narrow) -> p2 (wide). */
export function dashBars(
  p1: ScreenPt,
  p2: ScreenPt,
  halfWidth: number,
  steps = 6
): Array<{ x1: number; y1: number; x2: number; y2: number }> {
  const dx = p2.sx - p1.sx;
  const dy = p2.sy - p1.sy;
  const len = Math.hypot(dx, dy) || 1;
  const ux = -dy / len;
  const uy = dx / len;
  const bars: Array<{ x1: number; y1: number; x2: number; y2: number }> = [];
  for (let k = 1; k <= steps; k++) {
    const t = k / steps;
    const cx = p1.sx + dx * t;
    const cy = p1.sy + dy * t;
    const hw = halfWidth * t;
    bars.push({
      x1: cx + ux * hw,
      y1: cy + uy * hw,
      x2: cx - ux * hw,
      y2: cy - uy * hw,
    });
  }
  return bars;
}

/** Build a sine-wave SVG path string for wavy/either stereobonds. */
export function wavyPath(p1: ScreenPt, p2: ScreenPt, amp = 2.6): string {
  const dx = p2.sx - p1.sx;
  const dy = p2.sy - p1.sy;
  const len = Math.hypot(dx, dy) || 1;
  const ux = -dy / len;
  const uy = dx / len;
  const segs = Math.max(8, Math.round(len / 3));
  let d = `M ${p1.sx.toFixed(1)} ${p1.sy.toFixed(1)}`;
  for (let i = 1; i <= segs; i++) {
    const t = i / segs;
    const wave = Math.sin(t * Math.PI * 5) * amp;
    const x = p1.sx + dx * t + ux * wave;
    const y = p1.sy + dy * t + uy * wave;
    d += ` L ${x.toFixed(1)} ${y.toFixed(1)}`;
  }
  return d;
}

/** Point-in-polygon test for freehand lasso selection. */
export function pointInPolygon(x: number, y: number, poly: Array<[number, number]>): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const xi = poly[i][0];
    const yi = poly[i][1];
    const xj = poly[j][0];
    const yj = poly[j][1];
    const intersect = yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi + 1e-12) + xi;
    if (intersect) inside = !inside;
  }
  return inside;
}

/** Resolve publication bond stroke width from style metrics (scaled nicely for SVG viewBox). */
export function styleStrokeWidth(metrics?: Style2DMetrics): number {
  if (!metrics) return 2.1; // OSC Bold default feel
  return Math.max(1.1, Math.min(3.2, metrics.line_width_pt * 1.55));
}

/** Compute centroid of all neighbors for a simple inner-ring double bond offset side hint. */
export function doubleBondSideSign(
  idxA: number,
  idxB: number,
  atoms: Atom2DItem[],
  bonds: Bond2DItem[]
): number {
  const pa = atoms[idxA];
  const pb = atoms[idxB];
  if (!pa || !pb) return 1;
  const vx = pb.x2 - pa.x2;
  const vy = pb.y2 - pa.y2;
  let crossSum = 0;
  for (const b of bonds) {
    if (b.i === idxA && b.j !== idxB && atoms[b.j]) {
      const nb = atoms[b.j];
      crossSum += vx * (nb.y2 - pa.y2) - vy * (nb.x2 - pa.x2);
    } else if (b.j === idxA && b.i !== idxB && atoms[b.i]) {
      const nb = atoms[b.i];
      crossSum += vx * (nb.y2 - pa.y2) - vy * (nb.x2 - pa.x2);
    } else if (b.i === idxB && b.j !== idxA && atoms[b.j]) {
      const nb = atoms[b.j];
      crossSum += vx * (nb.y2 - pa.y2) - vy * (nb.x2 - pa.x2);
    } else if (b.j === idxB && b.i !== idxA && atoms[b.i]) {
      const nb = atoms[b.i];
      crossSum += vx * (nb.y2 - pa.y2) - vy * (nb.x2 - pa.x2);
    }
  }
  return crossSum >= 0 ? 1 : -1;
}

/**
 * Return true if the bond `(i, j)` participates in a cycle of size <= `maxRingSize`
 * (BFS shortest alternate path ignoring the direct edge).
 */
function isInSmallRing(idxA: number, idxB: number, bonds: Bond2DItem[], maxRingSize = 7): boolean {
  const adj = new Map<number, number[]>();
  for (const x of bonds) {
    if ((x.i === idxA && x.j === idxB) || (x.i === idxB && x.j === idxA)) continue;
    let la = adj.get(x.i);
    if (!la) {
      la = [];
      adj.set(x.i, la);
    }
    la.push(x.j);
    let lb = adj.get(x.j);
    if (!lb) {
      lb = [];
      adj.set(x.j, lb);
    }
    lb.push(x.i);
  }
  const visited = new Map<number, number>([[idxA, 0]]);
  const queue: number[] = [idxA];
  while (queue.length > 0) {
    const cur = queue.shift()!;
    const dist = visited.get(cur)!;
    if (dist + 1 >= maxRingSize) continue;
    for (const nb of adj.get(cur) ?? []) {
      if (nb === idxB) return true;
      if (!visited.has(nb)) {
        visited.set(nb, dist + 1);
        queue.push(nb);
      }
    }
  }
  return false;
}

/**
 * Perceive 2D double-bond (E)/(Z) configuration using CIP atomic-number priority
 * on acyclic non-aromatic double bonds (skips rings of size <= 7; returns `"E"`, `"Z"`, or `null`).
 */
export function perceiveDoubleBondEZ(
  bond: Bond2DItem,
  atoms: Atom2DItem[],
  bonds: Bond2DItem[]
): "E" | "Z" | null {
  if (bond.order !== 2 || bond.aromatic) return null;
  if (isInSmallRing(bond.i, bond.j, bonds, 7)) return null;
  const a = atoms[bond.i];
  const b = atoms[bond.j];
  if (!a || !b) return null;

  const getNeighbors = (idx: number, exclude: number): Atom2DItem[] => {
    const out: Atom2DItem[] = [];
    for (const x of bonds) {
      if (x.i === idx && x.j !== exclude && atoms[x.j]) out.push(atoms[x.j]);
      else if (x.j === idx && x.i !== exclude && atoms[x.i]) out.push(atoms[x.i]);
    }
    return out;
  };

  const nbsA = getNeighbors(bond.i, bond.j);
  const nbsB = getNeighbors(bond.j, bond.i);
  if (nbsA.length === 0 || nbsB.length === 0) return null;

  const pickHigher = (nbs: Atom2DItem[]): Atom2DItem | null => {
    if (nbs.length === 1) return nbs[0];
    if (nbs.length === 2) {
      if (nbs[0].atomic_num === nbs[1].atomic_num) return null;
      return nbs[0].atomic_num > nbs[1].atomic_num ? nbs[0] : nbs[1];
    }
    return null;
  };

  const hiA = pickHigher(nbsA);
  const hiB = pickHigher(nbsB);
  if (!hiA || !hiB) return null;

  // Cross-product sign relative to bond vector a -> b
  const vx = b.x2 - a.x2;
  const vy = b.y2 - a.y2;
  const cA = vx * (hiA.y2 - a.y2) - vy * (hiA.x2 - a.x2);
  const cB = vx * (hiB.y2 - b.y2) - vy * (hiB.x2 - b.x2);
  if (Math.abs(cA) < 1e-6 || Math.abs(cB) < 1e-6) return null;
  return cA * cB > 0 ? "Z" : "E";
}

/**
 * Compute a deterministic CIP priority signature for a substituent starting at `startIdx`,
 * exploring shells away from `centerIdx` up to depth 3 (sorted descending atomic numbers per shell).
 */
function cipShellSignature(
  centerIdx: number,
  startIdx: number,
  atoms: Atom2DItem[],
  bonds: Bond2DItem[],
  maxDepth = 3
): number[][] {
  const visited = new Set<number>([centerIdx, startIdx]);
  let frontier: number[] = [startIdx];
  const shells: number[][] = [[atoms[startIdx]?.atomic_num ?? 0]];

  for (let d = 0; d < maxDepth; d++) {
    const next: number[] = [];
    const nums: number[] = [];
    for (const cur of frontier) {
      for (const b of bonds) {
        const nb = b.i === cur ? b.j : b.j === cur ? b.i : -1;
        if (nb < 0 || visited.has(nb) || !atoms[nb]) continue;
        visited.add(nb);
        next.push(nb);
        const mult = b.aromatic || b.order === 4 ? 1 : Math.max(1, b.order);
        for (let k = 0; k < mult; k++) nums.push(atoms[nb].atomic_num);
      }
    }
    if (nums.length === 0) break;
    nums.sort((a, b) => b - a);
    shells.push(nums);
    frontier = next;
  }
  return shells;
}

function compareCipSignatures(a: number[][], b: number[][]): number {
  const maxLen = Math.max(a.length, b.length);
  for (let s = 0; s < maxLen; s++) {
    const sa = a[s] ?? [];
    const sb = b[s] ?? [];
    const m = Math.max(sa.length, sb.length);
    for (let i = 0; i < m; i++) {
      const diff = (sa[i] ?? 0) - (sb[i] ?? 0);
      if (diff !== 0) return diff;
    }
  }
  return 0;
}

/**
 * Perceive 2D tetrahedral (R)/(S) stereochemistry when explicit wedge/dash bonds
 * disambiguate a 3- or 4-coordinate chiral center with 4 strictly distinct CIP priorities.
 * Returns `"R"`, `"S"`, or `null` when undetermined or tied.
 */
export function perceiveStereocenterRS(
  atom: Atom2DItem,
  atoms: Atom2DItem[],
  bonds: Bond2DItem[]
): "R" | "S" | null {
  if (atom.symbol === "H") return null;
  const incident: Array<{ otherIdx: number; bond: Bond2DItem; stereoZ: number }> = [];
  for (const b of bonds) {
    if (b.i !== atom.index && b.j !== atom.index) continue;
    if (b.order !== 1 || b.aromatic) return null; // sp2/sp centers are not tetrahedral
    const otherIdx = b.i === atom.index ? b.j : b.i;
    if (!atoms[otherIdx]) continue;
    // Only trust stereo bond parity when the narrow end originates at this center (or either end for simple cases)
    let stereoZ = 0;
    if (b.i === atom.index && b.stereo === "wedge") stereoZ = 1;
    else if (b.i === atom.index && b.stereo === "dash") stereoZ = -1;
    incident.push({ otherIdx, bond: b, stereoZ });
  }
  if (incident.length < 3 || incident.length > 4) return null;
  if (!incident.some((x) => x.stereoZ !== 0)) return null;

  interface SubEntry {
    x: number;
    y: number;
    z: number;
    sig: number[][];
  }
  const subs: SubEntry[] = incident.map((inc) => {
    const o = atoms[inc.otherIdx];
    return {
      x: o.x2 - atom.x2,
      y: o.y2 - atom.y2,
      z: inc.stereoZ,
      sig: cipShellSignature(atom.index, inc.otherIdx, atoms, bonds),
    };
  });

  // Add implicit H at lowest priority opposite the explicit wedge/dash substituent
  if (subs.length === 3) {
    if (estimateImplicitH(atom, bonds) !== 1) return null;
    const avgZ = subs.reduce((acc, s) => acc + s.z, 0);
    const hz = avgZ > 0 ? -1 : avgZ < 0 ? 1 : 0;
    if (hz === 0) return null;
    subs.push({ x: 0, y: 0, z: hz, sig: [[1]] });
  }

  // Sort descending by CIP priority (highest = index 0, lowest = index 3)
  subs.sort((a, b) => compareCipSignatures(b.sig, a.sig));
  for (let i = 0; i < 3; i++) {
    if (compareCipSignatures(subs[i].sig, subs[i + 1].sig) === 0) return null; // tie => achiral/ambiguous
  }

  // Signed 3D volume of (v0 - v3), (v1 - v3), (v2 - v3) looking down center -> v3
  const v = (idx: number) => [subs[idx].x, subs[idx].y, subs[idx].z] as const;
  const [x0, y0, z0] = v(0);
  const [x1, y1, z1] = v(1);
  const [x2, y2, z2] = v(2);
  const [x3, y3, z3] = v(3);

  const ax = x0 - x3, ay = y0 - y3, az = z0 - z3;
  const bx = x1 - x3, by = y1 - y3, bz = z1 - z3;
  const cx = x2 - x3, cy = y2 - y3, cz = z2 - z3;
  // Cross product a x b dotted with c gives handedness in right-handed (x right, y up, z toward viewer)
  const det =
    ax * (by * cz - bz * cy) -
    ay * (bx * cz - bz * cx) +
    az * (bx * cy - by * cx);
  if (Math.abs(det) < 1e-6) return null;
  // Wait: in right-handed coords where +z points toward viewer and lowest priority (v3) is at -z,
  // clockwise 1 -> 2 -> 3 gives negative (a x b).z, hence det > 0 corresponds to R when a,b,c relative to v3?
  // Quick check: 1=(0,1,0), 2=(1,0,0), 3=(-1,0,0), 4=(0,0,-1) => CW 1->2->3 => R.
  // a=(0,1,1), b=(1,0,1), c=(-1,0,1) => det = 0 - 1*(1 - (-1)) + 1*(0 - 0) = -2 < 0 => R!
  return det < 0 ? "R" : "S";
}

/**
 * Rotate a 2D point around centroid `(cx, cy)` by `angleRad` radians.
 */
export function rotatePoint2D(
  x: number,
  y: number,
  cx: number,
  cy: number,
  angleRad: number
): [number, number] {
  const dx = x - cx;
  const dy = y - cy;
  const c = Math.cos(angleRad);
  const s = Math.sin(angleRad);
  return [cx + dx * c - dy * s, cy + dx * s + dy * c];
}
