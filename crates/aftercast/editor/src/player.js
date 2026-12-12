// The one player: the recording's sound, and after it the seconds the video goes on for
// (the timeline's tail). The file has nothing there, so a clock counts them, and everything
// that follows the playhead goes on as if it played.
const el = new Audio(); el.preload = "auto";
let after = null, since = 0; // seconds into the added end, or null: in the file; when it began counting, or 0: held
let recorded = Infinity, end = 0;
const changed = () => audio.onchange?.();
function now() {
  if (after == null) return el.currentTime;
  const t = recorded + after + (since ? ((performance.now() - since) / 1000) * el.playbackRate : 0);
  if (since && t >= end) { after = end - recorded; since = 0; changed(); return end; }
  return t;
}
function beyond(t, on) {
  el.pause(); after = Math.max(0, Math.min(t, end) - recorded); since = on ? performance.now() : 0; changed();
}
export const audio = {
  onchange: null,
  // The recording's length and the video's: the same but for an added end.
  span(r, e) { recorded = r; end = e; if (after != null && (e <= r || r + after > e)) this.currentTime = Math.min(now(), e); },
  get currentTime() { return now(); },
  set currentTime(t) {
    const on = !this.paused;
    if (end > recorded && t >= recorded - 0.001) return beyond(t, on);
    after = null; since = 0; el.currentTime = t;
    if (on) el.play().catch(() => {});
  },
  get paused() { return after == null ? el.paused : !since; },
  play() {
    if (after == null) return el.play();
    if (now() >= end - 0.01) { after = null; el.currentTime = 0; return el.play(); }
    since = performance.now(); changed(); return Promise.resolve();
  },
  pause() { if (after == null) return el.pause(); after = now() - recorded; since = 0; changed(); },
  get seeking() { return after == null && el.seeking; },
  get src() { return el.src; }, set src(v) { after = null; since = 0; el.src = v; },
  get playbackRate() { return el.playbackRate; }, set playbackRate(v) { el.playbackRate = v; },
  get muted() { return el.muted; }, set muted(v) { el.muted = v; },
  get volume() { return el.volume; }, set volume(v) { el.volume = v; },
};
el.onplay = el.onpause = () => { if (after == null) changed(); };
el.onended = () => { if (end > recorded) beyond(recorded, true); };
