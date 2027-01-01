// Which files show in the list, and in what order; each with its pieces under it.

// `want`: words, folder, stars (at least), colour, unused, by; `used`: how often each is played.
export function shown(files, { words = "", folder = "", stars = 0, colour = "", unused = false, by = "name", used = new Map() }) {
  const ws = words.toLowerCase().split(/\s+/).filter(Boolean), says = (...t) => { const all = t.filter(Boolean).join(" ").toLowerCase(); return ws.every(w => all.includes(w)); };
  const order = { name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }), date: (a, b) => b.at - a.at, length: (a, b) => (b.len ?? 0) - (a.len ?? 0), use: (a, b) => (used.get(b.key) ?? 0) - (used.get(a.key) ?? 0) }[by];
  const out = [];
  for (const f of files.filter(f => (!folder || f.folder === folder) && f.stars >= stars && (!colour || f.colour === colour) && !(unused && used.get(f.key))).sort((a, b) => order(a, b) || a.name.localeCompare(b.name))) {
    const own = says(f.name, f.note, f.folder), pieces = f.pieces.filter(p => own || says(p.words, f.name));
    if (own || pieces.length) out.push(f, ...pieces.map(p => ({ ...f, pieces: [], ...p })));
  }
  return out;
}
export const closest = (list, id) => (list.includes(id) ? list.filter(x => x !== id) : [...list, id]); // one more, or one less
