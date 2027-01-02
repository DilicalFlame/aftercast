// A voice from the microphone as a file, and how late it comes: the time a sound takes out of the
// speakers, and into the microphone again.
export function wav(parts, rate, from = 0, to = Infinity) { // `from` and `to`: seconds of what was recorded
  const all = parts.reduce((n, p) => n + p.length, 0), a = Math.max(0, Math.round(from * rate)), b = Math.min(all, Math.round(to * rate)), n = Math.max(0, b - a), out = new DataView(new ArrayBuffer(44 + n * 2));
  const word = (at, s) => [...s].forEach((c, i) => out.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF"); out.setUint32(4, 36 + n * 2, true); word(8, "WAVEfmt "); out.setUint32(16, 16, true); out.setUint16(20, 1, true); out.setUint16(22, 1, true); out.setUint32(24, rate, true); out.setUint32(28, rate * 2, true); out.setUint16(32, 2, true); out.setUint16(34, 16, true); word(36, "data"); out.setUint32(40, n * 2, true);
  let at = 0, k = 44; for (const p of parts) for (let i = 0; i < p.length; i++, at++) if (at >= a && at < b) { out.setInt16(k, Math.round(Math.max(-1, Math.min(1, p[i])) * 32767), true); k += 2; }
  return new Blob([out], { type: "audio/wav" });
}
export const middle = all => [...all].sort((a, b) => a - b)[all.length >> 1];
// How long after each of `times` (seconds) its click is heard in `x`, the middle of them; null
// when they are not clearly heard.
export function late(x, rate, times) {
  const loud = (a, b) => { let m = 0, at = a; for (let i = Math.max(0, a | 0); i < Math.min(x.length, b | 0); i++) if (Math.abs(x[i]) > m) { m = Math.abs(x[i]); at = i; } return [m, at]; }, found = [];
  for (const t of times) {
    const [hush] = loud((t - 0.1) * rate, t * rate), [m, at] = loud(t * rate, (t + 0.45) * rate); if (m < 0.01 || m < hush * 4) continue;
    let i = at; while (i > t * rate && Math.abs(x[i - 1]) + Math.abs(x[i - 2] ?? 0) > m * 0.2) i--; // where it begins
    found.push(i / rate - t);
  }
  const mid = found.length > times.length / 2 ? middle(found) : null;
  return mid != null && found.filter(f => Math.abs(f - mid) < 0.01).length > times.length / 2 ? mid : null;
}
