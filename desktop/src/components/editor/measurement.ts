import type { Atom2DItem } from "../../types/studio";

export interface GeometryMeasurement {
  type: "distance" | "angle" | "dihedral";
  label: string;
  value: string;
}

export function computeGeometryMeasurement(
  atoms: Atom2DItem[] | undefined | null,
  selectedIndices: number[],
): GeometryMeasurement | null {
  if (!atoms || selectedIndices.length < 2) return null;

  const pts = selectedIndices.map((i) => atoms[i]).filter(Boolean);
  const p3 = (a: Atom2DItem) => [a.x, a.y, a.z] as [number, number, number];
  const sub = (u: number[], v: number[]) => [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
  const dot = (u: number[], v: number[]) => u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
  const cross = (u: number[], v: number[]) => [
    u[1] * v[2] - u[2] * v[1],
    u[2] * v[0] - u[0] * v[2],
    u[0] * v[1] - u[1] * v[0],
  ];
  const norm = (u: number[]) => Math.sqrt(dot(u, u));

  if (pts.length === 2) {
    const a = pts[0];
    const b = pts[1];
    const dist = norm(sub(p3(a), p3(b)));
    return {
      type: "distance",
      label: `距离 (${a.symbol}#${a.index}-${b.symbol}#${b.index})`,
      value: `${dist.toFixed(3)} Å`,
    };
  }

  if (pts.length === 3) {
    const a = pts[0];
    const b = pts[1];
    const c = pts[2];
    const v1 = sub(p3(a), p3(b));
    const v2 = sub(p3(c), p3(b));
    const m1 = norm(v1);
    const m2 = norm(v2);
    if (m1 > 0.001 && m2 > 0.001) {
      const cosTheta = Math.max(-1, Math.min(1, dot(v1, v2) / (m1 * m2)));
      const angleDeg = (Math.acos(cosTheta) * 180) / Math.PI;
      return {
        type: "angle",
        label: `键角 (${a.symbol}#${a.index}-${b.symbol}#${b.index}-${c.symbol}#${c.index})`,
        value: `${angleDeg.toFixed(1)}°`,
      };
    }
  }

  if (pts.length >= 4) {
    const [a, b, c, d] = pts;
    const b1 = sub(p3(b), p3(a));
    const b2 = sub(p3(c), p3(b));
    const b3 = sub(p3(d), p3(c));
    const n1 = cross(b1, b2);
    const n2 = cross(b2, b3);
    const m1 = norm(n1);
    const m2 = norm(n2);
    const mb2 = norm(b2);
    const label = `二面角 (${a.symbol}#${a.index}-${b.symbol}#${b.index}-${c.symbol}#${c.index}-${d.symbol}#${d.index})`;
    if (m1 > 1e-6 && m2 > 1e-6 && mb2 > 1e-6) {
      const cosPhi = Math.max(-1, Math.min(1, dot(n1, n2) / (m1 * m2)));
      let phi = (Math.acos(cosPhi) * 180) / Math.PI;
      const sign = dot(cross(n1, n2), b2) < 0 ? -1 : 1;
      phi *= sign;
      const coplanar = Math.abs(Math.abs(phi) - 180) < 0.5 || Math.abs(phi) < 0.5;
      return {
        type: "dihedral",
        label,
        value: `${phi.toFixed(2)}°${coplanar ? " (共平面)" : ""}`,
      };
    }
    return { type: "dihedral", label, value: "共线原子，二面角无定义" };
  }

  return null;
}
