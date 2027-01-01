// Points: a value that changes over time, as `keys.rs` of ac-render has it. Each is
// `[at, value]`, and with a third that says how it comes there when it is not at one speed.
export const EASES = { smooth: u => u * u * (3 - 2 * u), linear: u => u, in: u => u * u, out: u => u * (2 - u), cut: () => 0 };
// The value at `t`, held before the first and after the last; undefined without points.
export function value(points, t) {
  if (!points?.length) return undefined;
  let a = 0, b = points.length; while (a < b) { const m = (a + b) >> 1; if (points[m][0] <= t) a = m + 1; else b = m; }
  if (a === points.length) return points[a - 1][1];
  if (!a) return points[0][1];
  const p = points[a - 1], n = points[a]; return p[1] + (n[1] - p[1]) * (EASES[n[2]] ?? EASES.linear)((t - p[0]) / Math.max(1e-6, n[0] - p[0]));
}
export const nearest = (points, t, by = 0.05) => points?.findIndex(p => Math.abs(p[0] - t) < by) ?? -1;
// The points with one at `t`, in place of one that is there already.
export function put(points = [], t, v, by = 0.05) {
  const i = nearest(points, t, by), list = points.map(p => [...p]);
  if (i >= 0) list[i][1] = +v.toFixed(4); else list.push([+Math.max(0, t).toFixed(3), +v.toFixed(4)]);
  return list.sort((p, q) => p[0] - q[0]);
}
// The fewest of them that stay within `off` of all, straight between each two.
export function thin(points, off) {
  if (points.length < 3) return points;
  const keep = new Set([0, points.length - 1]), todo = [[0, points.length - 1]];
  while (todo.length) {
    const [a, b] = todo.pop(), [t0, v0] = points[a], [t1, v1] = points[b]; let far = off, at = -1;
    for (let i = a + 1; i < b; i++) { const d = Math.abs(points[i][1] - (v0 + ((v1 - v0) * (points[i][0] - t0)) / Math.max(1e-6, t1 - t0))); if (d > far) { far = d; at = i; } }
    if (at > 0) { keep.add(at); todo.push([a, at], [at, b]); }
  }
  return points.filter((_, i) => keep.has(i));
}
// Sets one value's points among those of a thing; none: it stands still again.
export function withLine(keys, name, points) { const out = { ...keys }; if (points?.length) out[name] = points; else delete out[name]; return Object.keys(out).length ? out : undefined; }
