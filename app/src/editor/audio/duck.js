// What goes down when you speak, as a line over the video, in dB: as `duck.rs` of ac-render
// makes it from the times of the words.
export const PLAIN = { by: 6, before: 0.25, back: 0.8, pause: 1.5 }, DOWN = 0.3;
const lim = (v, a, b) => Math.max(a, Math.min(b, v));
// `spoken`: [from, to] in seconds of the video, in order.
export function duckLine(spoken, set) {
  const how = { ...PLAIN, ...set }, by = lim(how.by, 0, 60), before = lim(how.before, 0, 5), back = lim(how.back, 0.05, 10), least = Math.max(how.pause, before + DOWN + back), all = [];
  for (const [a, b] of spoken) { const l = all.at(-1); if (l && a - l[1] < least) l[1] = Math.max(l[1], b); else all.push([a, b]); }
  return all.flatMap(([a, b]) => [[a - before - DOWN, 0], [a - before, -by, "smooth"], [b, -by], [b + back, 0, "smooth"]]);
}
// Where words are heard, in seconds of the video, from the project's lines and its edit.
// `voices`: [from, to] of each voice put in beside the recording, as one long word.
export function spoken(P, voices = []) {
  const silent = t => P.muted.some(r => t >= r[0] && t < r[1]), said = P.chunks.filter(c => !c.noise).flatMap(c => (c.w.length ? c.w.map(w => [w[1], w[2]]) : [[c.s, c.e]])).filter(([a, b]) => !silent((a + b) / 2)), out = [...voices];
  let at = 0;
  for (const s of P.plan) { if (s.speed >= 0.25) for (const w of said) { const a = Math.max(w[0], s.start), b = Math.min(w[1], s.end); if (b - a > 0.01) out.push([at + (a - s.start) / s.speed, at + (b - s.start) / s.speed]); } at += (s.end - s.start) / s.speed; }
  return out.sort((p, q) => p[0] - q[0]);
}
