// How one picture comes in after another: its words with their fields, as `Way` of ac-render
// reads them, and how the page draws it.

const LEN = { whip: 0.3, push: 0.6, cover: 0.6, reveal: 0.6, wipe: 0.5, zoom: 0.5, flash: 0.4, dip: 0.6, iris: 0.6, blur: 0.5, slice: 0.5, dissolve: 0.6 };
const AHEAD = { middle: 0.5, before: 1 };
// The fields each kind has besides its length and where it sits.
export const FIELDS = { dip: ["colour", "ease"], flash: ["colour", "ease"], wipe: ["soft", "ease"], iris: ["soft", "ease"], dissolve: ["ease"], push: ["ease"], whip: ["ease"], cover: ["ease"], reveal: ["ease"], zoom: ["ease"] };

// { name, kind, dir, d, at, ahead, soft, colour, ease, sound }, or null for a cut.
export function trans(into) {
  if (!into) return null;
  const [name, ...rest] = into.trim().split(/\s+/), [kind, dir = ""] = name.split("-");
  if (!(kind in LEN)) return null;
  const w = { name, kind, dir, d: LEN[kind], at: "after" };
  for (const p of rest) { const i = p.indexOf("="); if (i < 0) w.d = parseFloat(p) || w.d; else w[p.slice(0, i)] = p.slice(i + 1); }
  w.d = Math.max(0.05, Math.min(3, w.d)); w.ahead = AHEAD[w.at] ?? 0; w.soft = w.soft == null ? undefined : Math.max(0, Math.min(1, +w.soft || 0));
  if (w.sound) w.sound = w.sound.replaceAll("%20", " ");
  return w;
}
// And back into words: what is as usual is left out.
export function said(w) {
  const has = FIELDS[w.kind] ?? [], own = k => has.includes(k) && w[k] != null && w[k] !== "";
  return [w.name, w.d === LEN[w.kind] ? "" : +w.d.toFixed(2), w.at && w.at !== "after" ? "at=" + w.at : "", own("soft") ? "soft=" + +(+w.soft).toFixed(2) : "", own("colour") ? "colour=" + w.colour : "", own("ease") ? "ease=" + w.ease : "", w.sound ? "sound=" + w.sound.replaceAll(" ", "%20") : ""].filter(x => x !== "").join(" ");
}

const clip = v => Math.max(0, Math.min(1, v)), smooth = t => { t = clip(t); return t * t * (3 - 2 * t); };
const EASE = { in: q => q * q, out: q => 1 - (1 - q) ** 2, both: smooth };
const SIDE = { left: [100, 0], right: [-100, 0], up: [0, 100], down: [0, -100] }, TO = { left: "to left", right: "to right", up: "to top", down: "to bottom" };
// How the picture that comes (`inn`) or the one that goes looks at `q`, from 0 to 1:
// { tx, op, mask, blur }.
export function drawn(w, q, inn) {
  const e = (EASE[w.ease] ?? (x => x))(clip(q)), out = { tx: "", op: 1, mask: "", blur: 0 }, side = SIDE[w.dir] ?? SIDE.left;
  const slid = k => `translate(${side[0] * k}%, ${side[1] * k}%)`;
  switch (w.kind) {
    case "push": case "whip": out.tx = slid(inn ? 1 - e : -e); if (w.kind === "whip") out.blur = Math.sin(e * Math.PI) * 9; break;
    case "cover": if (inn) out.tx = slid(1 - e); break;
    case "reveal": if (!inn) out.tx = slid(-e); break;
    case "dissolve": case "slice": if (inn) out.op = e; break;
    case "blur": if (inn) out.op = e; out.blur = (inn ? 1 - e : e) * 10; break;
    case "zoom": if (inn) out.op = 1 - smooth(2 - 2 * e); else out.tx = `scale(${Math.min(80, 1 / Math.max(0.0125, smooth(1 - 2 * e)))})`; break;
    case "dip": case "flash": out.op = +(e < turns(w) ? !inn : inn); break;
    case "wipe": case "iris": if (inn) {
      const s = Math.max(0.004, w.soft ?? (w.kind === "iris" ? 1 : 0)), b = e * (1 + s), stops = `#000 ${(b - s) * 100}%, #0000 ${b * 100}%`;
      out.mask = w.kind === "iris" ? `radial-gradient(circle farthest-corner at 50% 50%, ${stops})` : `linear-gradient(${TO[w.dir]}, ${stops})`;
    }
  }
  return out;
}
// A dip without fields is ffmpeg's own, which turns early and is never all black.
const plain = w => w.soft == null && !w.colour && !w.ease, turns = w => (plain(w) ? 0.2 : 0.5);
// The colour over both of them, at the middle of a dip or a flash: { c, a } or null.
export function veil(w, q) {
  if (w.kind !== "dip" && w.kind !== "flash") return null;
  const e = (EASE[w.ease] ?? (x => x))(clip(q)), c = w.colour || (w.kind === "flash" ? "#fff" : "#000"), p = 1 - e;
  return { c, a: !plain(w) ? 1 - Math.abs(2 * e - 1) : e < 0.2 ? 1 - p * smooth((p - 0.8) / 0.2) : 1 - e * (1 - smooth((p - 0.2) / 0.8)) };
}
// The ways in of a row, `list` of { c, a, b }: where each begins and how long it is, as
// `shots` of ac-render lays them. By the clip that comes: { w, prev, from, d }.
export function wayIn(list, i) {
  const x = list[i], w = x && trans(x.c.into); if (!w) return null;
  const prev = i > 0 && list[i - 1].b >= x.a - 0.05 ? list[i - 1] : null;
  const lead = Math.min(w.d * w.ahead, prev ? (prev.b - prev.a) * 0.9 : x.a), d = Math.min(w.d, (x.b - x.a) * 0.9 + lead);
  return { w, prev, from: x.a - lead, d };
}
