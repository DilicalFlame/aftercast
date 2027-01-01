// How even a sound is: what ffmpeg's `acompressor` and `sidechaincompress` do, sample by sample
// the same, so that what is heard here is what is exported.
const lim = (v, a, b) => Math.max(a, Math.min(b, v));
// The five numbers, made from the one slider or each as it was set (`even` of chain.rs).
export function numbers(v = {}) {
  const a = lim(v.amount ?? 0.5, 0, 1), threshold = -20 - 28 * a, ratio = 1 + 4 * a, of = (k, plain, lo, hi) => lim(v[k] ?? plain, lo, hi);
  return { threshold: of("threshold", threshold, -60, 0), ratio: of("ratio", ratio, 1, 20), attack: of("attack", 5, 0.1, 500), release: of("release", 120, 10, 3000), makeup: of("makeup", 25 * a * (1 - 1 / ratio), 0, 30) };
}
// How the voice presses down what goes down when you speak (`DUCK` of sound.rs).
export const DUCK = { threshold: 20 * Math.log10(0.015), ratio: 6, attack: 40, release: 500, makeup: 0, mix: 0.6 };

// Gives the gain for each sample of a key. Sent to the sound's own thread as its text, so it
// uses nothing from outside itself.
export function evener(rate) {
  let slope = 0, n = {}, up, down, thres, from, to, low, high, ends, makeup, mix;
  return {
    set(v) {
      if (JSON.stringify(v) === JSON.stringify(n)) return; n = { ...v };
      const t = 10 ** (v.threshold / 20), knee = Math.sqrt(2.82843);
      up = Math.min(1, 1 / ((v.attack * rate) / 4000)); down = Math.min(1, 1 / ((v.release * rate) / 4000));
      thres = Math.log(t); low = Math.log(t / knee); high = Math.log(t * knee); from = (t / knee) ** 2; ends = [(low - thres) / v.ratio + thres, (high - thres) / v.ratio + thres]; to = v.ratio;
      makeup = 10 ** (v.makeup / 20); mix = v.mix ?? 1;
    },
    gain(l, r) { // the loudness of the two sides together; louder than the threshold, it is held
      const x = ((Math.abs(l) + Math.abs(r)) / 2) ** 2; slope += (x - slope) * (x > slope ? up : down);
      let g = 1;
      if (slope > from) {
        const s = Math.log(slope) * 0.5; let y = (s - thres) / to + thres;
        if (s < high) { // the bend: round, from nothing to all of it
          const w = high - low, k = (s - low) / w, p0 = low, p1 = ends[1], m0 = w, m1 = w / to;
          y = (2 * p0 + m0 - 2 * p1 + m1) * k ** 3 + (-3 * p0 - 2 * m0 + 3 * p1 - m1) * k ** 2 + m0 * k + p0;
        }
        g = Math.exp(y - s);
      }
      return g * makeup * mix + 1 - mix;
    },
  };
}
