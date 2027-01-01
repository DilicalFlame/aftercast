// The two sides of a sound: how much of each goes to each (`sides` of chain.rs), as left from
// left, left from right, right from left, right from right.
export function matrix(v = {}) {
  const [a, b, c, d] = { swap: [0, 1, 1, 0], left: [1, 0, 1, 0], right: [0, 1, 0, 1] }[v.how] ?? [1, 0, 0, 1], w = Math.max(0, Math.min(2, v.width ?? 1)), s = (1 + w) / 2, o = (1 - w) / 2;
  return [s * a + o * c, s * b + o * d, o * a + s * c, o * b + s * d];
}
// A place between the speakers: the side it goes away from gets quieter.
export const placed = pan => { const p = Math.max(-1, Math.min(1, pan || 0)); return [1 - Math.max(0, p), 0, 0, 1 + Math.min(0, p)]; };
