// The one player: the recording's sound, and the stretches of the video that are not in the
// file: where the voice waits, and the seconds the video goes on for after the recording (the
// timeline's tail). The file has nothing there, so a clock counts them, and everything that
// follows the playhead goes on as if it played.
const el = new Audio(); el.preload = "auto";
// Each stretch from `a` to `b` seconds of the recording, which pass `pace` to a second.
let still = [], end = 0;
let at = null, off = 0, since = 0; // the one it is in, or null: in the file; how far into it; when it began counting, or 0: held
const changed = () => audio.onchange?.();
function now() {
  if (!at) return el.currentTime;
  const t = at.a + off + (since ? ((performance.now() - since) / 1000) * el.playbackRate * at.pace : 0);
  if (!since || t < at.b) return t;
  if (at.b >= end - 0.001) { off = at.b - at.a; since = 0; changed(); return end; } // the end of it all
  const on = at.b; at = null; since = 0; el.currentTime = on; el.play().catch(() => {}); changed(); // the file goes on
  return on;
}
function into(s, t, on) { el.pause(); at = s; off = Math.max(0, Math.min(t, s.b) - s.a); since = on ? performance.now() : 0; changed(); }
const found = t => still.find(s => t >= s.a - 0.0005 && (t < s.b || s.b >= end - 0.001));
export const audio = {
  onchange: null,
  el, // for the graph its sound goes through
  // The recording's length, the video's end, and the stretches where the voice waits.
  span(recorded, last, waits = []) {
    const t = now(), on = !this.paused, was = !!at;
    still = [...waits, ...(last > recorded ? [{ a: recorded, b: last, pace: 1 }] : [])]; end = last;
    if (was) { at = null; since = 0; this.currentTime = Math.min(t, last || t); if (on && !at) el.play().catch(() => {}); }
  },
  // Whether the voice waits at a second of the recording, or as it gets there from `before`.
  waits(t, before = t) { const s = still.find(s => t >= s.a - 0.01 && before < s.a + 0.001 && t < s.a + 0.3); return !at && s ? s : null; },
  get waiting() { return !!at; },
  get currentTime() { return now(); },
  set currentTime(t) {
    const on = !this.paused, s = found(t);
    if (s) return into(s, t, on);
    at = null; since = 0; el.currentTime = t;
    if (on) el.play().catch(() => {});
  },
  get paused() { return at ? !since : el.paused; },
  play() {
    if (!at) return el.play();
    if (at.b >= end - 0.001 && now() >= end - 0.01) { at = null; el.currentTime = 0; return el.play(); }
    since = performance.now(); changed(); return Promise.resolve();
  },
  pause() { if (!at) return el.pause(); off = now() - at.a; since = 0; changed(); },
  get seeking() { return !at && el.seeking; },
  get src() { return el.src; }, set src(v) { at = null; since = 0; el.src = v; },
  get playbackRate() { return el.playbackRate; },
  set playbackRate(v) { if (at && since) { off = now() - at.a; since = performance.now(); } el.playbackRate = v; el.preservesPitch = v >= 0.5; }, // slower than that only a tape is heard,
  get muted() { return el.muted; }, set muted(v) { el.muted = v; },
  get volume() { return el.volume; }, set volume(v) { el.volume = v; },
};
el.onplay = el.onpause = () => { if (!at) changed(); };
el.onended = () => { const s = still.at(-1); if (s && s.b >= end - 0.001) into(s, s.a, true); };
