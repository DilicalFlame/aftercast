// The rules of captions: which line is quick to read, which caption was changed, and how the
// word being said moves, in the numbers `captions_ass` of ac-render has.

// The quickest caption of each line, by the line's number.
export function byLine(chunks, all) {
  const out = new Map(); let i = 0;
  for (const c of all) {
    while (i + 1 < chunks.length && chunks[i + 1].s <= c.at + 0.05) i++;
    if (chunks[i] && c.level > (out.get(chunks[i].n)?.level ?? 0)) out.set(chunks[i].n, c);
  }
  return out;
}
// Changed by hand: other words than its line, or another time. One that was made short stays a
// second, or until the next one.
export function changed(c) {
  if (c.text || !c.line) return true;
  const [a, b] = c.line;
  return Math.abs(c.start - a) > 0.02 || (Math.abs(c.end - b) > 0.02 && !(c.end > b && c.end <= a + 1.02 && b < a + 1));
}
/* ---- the looks ---- */
// The styles offered: a name, its skin and how the word being said stands out.
export const STYLES = [["Plain", "plain", ""], ["In a box", "box", ""], ["Big", "big", ""], ["Yellow", "yellow", ""], ["Coloured", "big", "colour"], ["Boxed word", "big", "box"], ["Box goes along", "big", "slide"], ["Filled", "big", "sweep"], ["Bounces", "big", "bounce"], ["One at a time", "one", "bounce"]];
const between = (t, a, b, from, to) => from + (to - from) * Math.min(1, Math.max(0, (t - a) / (b - a)));
// What a word looks like `t` seconds after it began to be said (`gone`: after the next one did),
// as a style; `len`: how long it is said.
export function moved(light, t, gone, len) {
  if (light === "bounce") return gone == null && t >= 0 ? `transform:scale(${(t < 0.07 ? between(t, 0, 0.07, 1, 1.26) : between(t, 0.07, 0.17, 1.26, 1.08)).toFixed(3)})` : "";
  if (light === "slide") { const on = t < 0 ? 0 : gone == null ? between(t, 0, 0.12, 0, 1) : between(gone, 0, 0.12, 1, 0); return on ? `--on:${on.toFixed(3)}` : ""; }
  if (light === "sweep") return `--on:${between(t, 0, Math.max(0.01, len), 0, 1).toFixed(3)}`;
  return "";
}
const bare = w => w.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{M}\p{N}]+$/gu, "").toLowerCase();
export const isStrong = (list, w) => !!list?.some(s => s.toLowerCase() === bare(w));
export const strongWith = (list = [], w) => (isStrong(list, w) ? list.filter(s => s.toLowerCase() !== bare(w)) : [...list, bare(w)]);
