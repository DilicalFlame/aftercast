// How loud a sound is as the players measure it (ITU-R BS.1770, EBU R 128): now, over the last
// three seconds, over all of it, and its highest true peak.

// Sent to the sound's own thread as its text, so it uses nothing from outside itself.
export function meter(rate) {
  // The ear's weighting: a shelf for the head, then a cut of the lows.
  const shelf = (() => { const f = 1681.974450955533, G = 3.999843853973347, Q = 0.7071752369554196, K = Math.tan((Math.PI * f) / rate), V = 10 ** (G / 20), B = V ** 0.4996667741545416, a0 = 1 + K / Q + K * K; return [(V + (B * K) / Q + K * K) / a0, (2 * (K * K - V)) / a0, (V - (B * K) / Q + K * K) / a0, (2 * (K * K - 1)) / a0, (1 - K / Q + K * K) / a0]; })();
  const cut = (() => { const f = 38.13547087602444, Q = 0.5003270373238773, K = Math.tan((Math.PI * f) / rate), a0 = 1 + K / Q + K * K; return [1, -2, 1, (2 * (K * K - 1)) / a0, (1 - K / Q + K * K) / a0]; })();
  const side = () => ({ a: [0, 0, 0, 0], b: [0, 0, 0, 0], last: new Float64Array(12), at: 0 });
  const run = ([b0, b1, b2, a1, a2], z, x) => { const y = b0 * x + b1 * z[0] + b2 * z[1] - a1 * z[2] - a2 * z[3]; z[1] = z[0]; z[0] = x; z[3] = z[2]; z[2] = y; return y; };
  // Between two samples, four times as fine: where a peak may hide.
  const between = [1, 2, 3].map(p => Array.from({ length: 12 }, (_, i) => { const t = i - 6 + p / 4, w = 0.5 + 0.5 * Math.cos((Math.PI * t) / 6); return (t ? Math.sin(Math.PI * t) / (Math.PI * t) : 1) * (Math.abs(t) < 6 ? w : 0); }));
  const step = Math.round(rate / 10), tens = []; // the power of each tenth of a second
  const heap = new Float64Array(1800), many = new Uint32Array(1800); // how many tenths were how loud, by a twentieth of a dB from -70 up
  let sides, sum, n, peak;
  const start = () => { sides = [side(), side()]; sum = 0; n = 0; peak = 0; tens.length = 0; heap.fill(0); many.fill(0); };
  const lufs = p => (p > 0 ? -0.691 + 10 * Math.log10(p) : -Infinity), mean = a => a.reduce((s, x) => s + x, 0) / a.length;
  start();
  return {
    start,
    push(l, r) {
      const io = [l, r];
      for (let c = 0; c < 2; c++) {
        const s = sides[c], x = io[c], y = run(cut, s.b, run(shelf, s.a, x)); sum += y * y;
        s.last[s.at] = x; s.at = (s.at + 1) % 12; if (Math.abs(x) > peak) peak = Math.abs(x);
        if (Math.abs(x) > peak * 0.5) for (const f of between) { let v = 0; for (let i = 0; i < 12; i++) v += f[i] * s.last[(s.at + i) % 12]; if (Math.abs(v) > peak) peak = Math.abs(v); }
      }
      if (++n < step) return;
      tens.push(sum / n); sum = 0; n = 0; if (tens.length > 30) tens.shift();
      if (tens.length < 4) return;
      const p = mean(tens.slice(-4)), at = Math.floor((lufs(p) + 70) * 20); // 0.4 s, a new one each tenth
      if (at >= 0) { const i = Math.min(1799, at); heap[i] += p; many[i]++; }
    },
    read() {
      const over = from => { let p = 0, c = 0; for (let i = Math.max(0, from); i < 1800; i++) { p += heap[i]; c += many[i]; } return c ? lufs(p / c) : -Infinity; };
      const all = over(0), rest = all > -Infinity ? over(Math.round((all - 10 + 70) * 20)) : all;
      return { now: tens.length >= 4 ? lufs(mean(tens.slice(-4))) : -Infinity, short: tens.length >= 30 ? lufs(mean(tens)) : -Infinity, whole: rest, peak: 20 * Math.log10(peak || 1e-9) };
    },
  };
}
