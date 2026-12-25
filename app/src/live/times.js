// Where a moment is in a recording, in seconds: its files one after the other, pauses left out
// (ac_core::time::rec_t). files: [{ start, stop?, pauses?: [{ from, to }] }].
export function recorded(files, when) {
  const t = Date.parse(when);
  let before = 0;
  for (const f of files) {
    const from = Date.parse(f.start), stop = f.stop ? Date.parse(f.stop) : Infinity;
    if (t < from) return null;
    const until = Math.min(t, stop);
    let ms = until - from;
    for (const p of f.pauses ?? []) ms -= Math.max(0, Math.min(until, Date.parse(p.to)) - Math.min(until, Date.parse(p.from)));
    if (t <= stop) return before + ms / 1000;
    before += ms / 1000;
  }
  return null;
}
// The other way round: the moment `s` seconds into one file.
export function when(file, s) {
  let ms = Date.parse(file.start) + s * 1000;
  for (const p of file.pauses ?? []) if (ms > Date.parse(p.from)) ms += Date.parse(p.to) - Date.parse(p.from);
  return new Date(ms).toISOString();
}
// The planned chapters of outline.md: "Tokenizer (8 min)" a line.
export const plan = text => (text ?? "").split("\n").map(l => l.trim().replace(/^[-*+]?\s*(\d+[.)])?\s*/, "")).filter(l => l && !l.startsWith("#"))
  .map(l => { const m = l.match(/^(.*?) \((\d+) min\)$/); return m ? { title: m[1], min: +m[2] } : { title: l, min: 0 }; });
export const written = items => items.filter(i => i.title.trim()).map(i => i.title.trim() + (i.min ? ` (${i.min} min)` : "")).join("\n") + "\n";
