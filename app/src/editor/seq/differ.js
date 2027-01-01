// What one change turned a timeline into another, when it was to one clip, one track or the
// whole: the same `Do` the core has.
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// The fields that differ, null for one that is gone.
function fields(was, now) {
  const set = {};
  for (const k of new Set([...Object.keys(was), ...Object.keys(now)])) if (!same(was[k], now[k])) set[k] = now[k] ?? null;
  return set;
}
export function differ(was, now) {
  const { clips: c0, tracks: t0, ...w0 } = was, { clips: c1, tracks: t1, ...w1 } = now;
  const list = (a, b) => (a.length === b.length && a.every((x, i) => x.id === b[i].id) ? b.filter((x, i) => !same(x, a[i])) : null);
  const clips = list(c0, c1), tracks = list(t0, t1), whole = fields(w0, w1), n = Object.keys(whole).length;
  if (!clips || !tracks) return null;
  if (clips.length + tracks.length + (n ? 1 : 0) === 0) return "same";
  if (clips.length + tracks.length + (n ? 1 : 0) > 1) return null;
  if (n) return { do: "whole", set: whole };
  const [one] = clips.length ? clips : tracks, old = (clips.length ? c0 : t0).find(x => x.id === one.id);
  return { do: clips.length ? "set" : "track", id: one.id, set: fields(old, one) };
}
