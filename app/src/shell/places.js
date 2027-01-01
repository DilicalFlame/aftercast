// The places a tab can show. The shapes are those of crates/aftercast/src/links.rs.
export function read(place) { // "editor/ep2/spelling?t=8" to its parts
  const [path, query = ""] = place.split("?");
  const [kind, ...rest] = path.split("/");
  return { kind, rest: rest.map(decodeURIComponent), q: Object.fromEntries(new URLSearchParams(query)) };
}
// What a tab is called and which icon it has, until its page knows better.
export const KINDS = {
  home: ["Home"], new: ["Home"], search: ["Home"], welcome: ["Home"],
  sessions: ["Past sessions", "folder"], session: ["Session", "film"], series: ["Series", "book"],
  editor: ["Project", "film"], live: ["Go live", "live"], record: ["Record", "rec"], rehearse: ["Rehearsal", "live"],
  player: ["Player", "play"], overlays: ["Overlays", "layers"], library: ["Library", "pic"],
  settings: ["Settings", "gear"], addons: ["Settings", "gear"], update: ["Settings", "gear"],
};
// One tab a project, a session and a series, and one a video of a project that was opened in a
// tab of its own ("?film=<id>"); everything else has one tab. What opens over Home
// is in Home's tab.
export function tabOf(place) {
  const { kind, rest, q } = read(place);
  if (["home", "new", "search", "welcome"].includes(kind)) return "home";
  if (["editor", "session", "series"].includes(kind)) return `${kind}/${rest[0]}` + (kind === "editor" && q.film ? `?film=${q.film}` : "");
  if (["settings", "addons", "update"].includes(kind)) return "settings";
  return kind;
}
// Those that were opened first, the last one on top; the others stay in the order they have.
export function latest(items, opened) {
  const rank = i => { const n = opened.indexOf(i.place); return n < 0 ? opened.length : n; };
  return items.toSorted((a, b) => rank(a) - rank(b));
}
