// What was found, for showing: which words of a text match, and the part of a long one to show.
const KIND = {
  spoken: ["Said", "mic"], chat: ["Chat", "chat"], question: ["Question", "chat"], typed: ["Typed", "keys"], shell: ["Typed", "code"],
  screen: ["On screen", "screen"], commit: ["Commit", "hash"], chapter: ["Chapter", "flag"], note: ["Your note", "note"], quest: ["Quest", "star"],
};
export const kind = k => KIND[k] ?? [k, "note"];

export function parts(text, query, most = 150) { // [[text, matches]]
  const words = query.split(/\s+/).filter(w => w && !/^\w+:/.test(w)).map(w => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  text = text.replace(/\s+/g, " ").trim();
  if (!words.length) return [[text.slice(0, most), false]];
  const all = words.join("\\W+"), re = new RegExp(`(${all}|${words.join("|")})`, "iu");
  if (text.length > most) {
    const at = Math.max(text.search(new RegExp(all, "iu")), 0) || Math.max(text.search(re), 0);
    let from = Math.max(0, Math.min(at - most / 3, text.length - most));
    if (from) from = text.indexOf(" ", from) + 1;
    let to = from + most;
    if (to < text.length) to = Math.max(text.lastIndexOf(" ", to), from + 1);
    text = (from ? "… " : "") + text.slice(from, to) + (to < text.length ? " …" : "");
  }
  return text.split(new RegExp(re.source, "giu")).map((t, i) => [t, i % 2 === 1]).filter(p => p[0]);
}
