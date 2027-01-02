// What is put right before a sound is played: how much of each take of the voice is heard, hum,
// a sharp S, and stretches of one height turned down. As `takes.rs`, `chain.rs` and `repairs.rs`
// of ac-render do it, with the same numbers.
const lim = (v, a, b) => Math.max(a, Math.min(b, v));
// The share of each take in `order`. Each goes over what the ones before it left.
// `plain`: the voice alone is heard where nothing else was said.
export function shares(mix, order, plain) {
  const out = []; for (const name of order) {
    const much = name === "recorded" ? 1 : lim(mix?.[name] ?? (name === "clean" && plain ? 1 : 0), 0, 1);
    out.forEach((v, i) => (out[i] = v * (1 - much))); out.push(much);
  }
  return out;
}
// The mains and what rings above them, each as a bell three hertz to a side.
export function hums(v) {
  const db = -40 * lim(v?.amount ?? 0.8, 0, 1), hz = lim(v?.hz ?? 50, 40, 70); if (!v || !db) return [];
  return [1, 2, 3, 4, 5, 6, 7, 8].map(k => ({ type: "peaking", hz: hz * k, db, q: (hz * k) / 6 / 10 ** (db / 40) }));
}
// What holds the sharpness of an S down, above `SHARP` hertz.
export const SHARP = 5500;
export function softer(v) { const a = lim(v?.amount ?? 0.5, 0, 1); return { threshold: -24 - 20 * a, ratio: 1 + 7 * a, attack: 1, release: 60, makeup: 0 }; }
// A box (from, to, lowest hertz, highest, dB) as bells side by side.
export function bells([, , from, to, db]) {
  const low = lim(from, 20, 19000), octaves = Math.max(0.02, Math.log2(lim(to, 21, 20000) / low)), n = Math.ceil(octaves * 3), each = octaves / n;
  const q = Math.min(40, Math.sqrt(2 ** each) / (2 ** each - 1)), all = lim(db, -60, 0), deep = Math.ceil(-all / 10), out = [];
  for (let i = 0; i < n; i++) for (let k = 0; k < deep; k++) out.push({ type: "peaking", hz: low * 2 ** (each * (i + 0.5)), q, db: all / deep });
  return out;
}
