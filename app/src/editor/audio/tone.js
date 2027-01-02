// The tone of a sound: a low cut, a low shelf, three bells and a high shelf, with the numbers
// the browser's own filters and ffmpeg's both go by (see chain.rs of ac-render).
export const BANDS = { cut: ["highpass", 80, 0], low: ["lowshelf", 150, 0], one: ["peaking", 300, 0, 1], two: ["peaking", 1000, 0, 1], three: ["peaking", 3500, 0, 1], high: ["highshelf", 9000, 0] };
export const RATE = 48000;
const lim = (v, a, b) => Math.max(a, Math.min(b, v));
// The bands of a step that do something: what each is, at which hertz, how many dB, how narrow.
export const bands = values => Object.entries(BANDS).flatMap(([name, [type]]) => {
  const v = values?.[name]; if (!v) return [];
  const b = { name, type, hz: lim(v[0], 20, 20000), db: lim(v[1] ?? 0, -24, 24), q: lim(v[2] ?? 1, 0.1, 18) };
  return type !== "highpass" && !b.db ? [] : [b];
});
// b0 b1 b2 a1 a2, as the Audio EQ Cookbook has them.
export function coefs({ type, hz, db, q }, rate = RATE) {
  const w = (2 * Math.PI * hz) / rate, c = Math.cos(w), s = Math.sin(w), A = 10 ** (db / 40), all = (b, a) => [b[0] / a[0], b[1] / a[0], b[2] / a[0], a[1] / a[0], a[2] / a[0]];
  if (type === "highpass") { const al = s / (2 * Math.SQRT1_2); return all([(1 + c) / 2, -(1 + c), (1 + c) / 2], [1 + al, -2 * c, 1 - al]); }
  if (type === "lowpass") { const al = s / (2 * Math.SQRT1_2); return all([(1 - c) / 2, 1 - c, (1 - c) / 2], [1 + al, -2 * c, 1 - al]); }
  if (type === "peaking") { const al = s / (2 * q); return all([1 + al * A, -2 * c, 1 - al * A], [1 + al / A, -2 * c, 1 - al / A]); }
  const r = s * Math.SQRT2 * Math.sqrt(A), k = type === "lowshelf" ? 1 : -1; // a shelf as steep as it gets without a hump
  return all([A * (A + 1 - k * (A - 1) * c + r), k * 2 * A * (A - 1 - k * (A + 1) * c), A * (A + 1 - k * (A - 1) * c - r)], [A + 1 + k * (A - 1) * c + r, -k * 2 * (A - 1 + k * (A + 1) * c), A + 1 + k * (A - 1) * c - r]);
}
// How many dB louder a hertz comes out: the curve that is drawn.
export function response(values, hz, rate = RATE) {
  let db = 0;
  for (const b of bands(values)) {
    const [b0, b1, b2, a1, a2] = coefs(b, rate), w = (2 * Math.PI * hz) / rate, c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
    db += 10 * Math.log10(((b0 + b1 * c1 + b2 * c2) ** 2 + (b1 * s1 + b2 * s2) ** 2) / ((1 + a1 * c1 + a2 * c2) ** 2 + (a1 * s1 + a2 * s2) ** 2));
  }
  return db;
}
// Where to start from.
export const STARTS = [
  ["Voice", { cut: [80], one: [300, -2, 1], three: [3500, 3, 0.9], high: [10000, 2] }],
  ["Less boom", { cut: [100], low: [180, -5], one: [250, -2.5, 1.2] }],
  ["Less nose", { cut: [80], two: [950, -5, 1.6], three: [3500, 1.5, 1] }],
  ["Phone", { cut: [420], one: [500, -4, 1], two: [1600, 7, 0.8], high: [3400, -22] }],
  ["Radio", { cut: [70], low: [130, 4], one: [350, -3, 1.1], three: [4000, 4, 0.8], high: [11000, 2] }],
  ["Air", { cut: [60], high: [9500, 6] }],
];
