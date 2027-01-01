// Lengths and days, in the words the app uses for them.
export function clock(s) { // 9:27, 1:24:10
  s = Math.max(0, Math.round(s));
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, two = n => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}
export function day(when, now = new Date()) { // today, yesterday, Tuesday, 9 December, 9 December 2025
  const d = new Date(when), start = t => new Date(t.getFullYear(), t.getMonth(), t.getDate());
  const ago = Math.round((start(now) - start(d)) / 864e5);
  if (ago === 0) return "today";
  if (ago === 1) return "yesterday";
  if (ago > 1 && ago < 7) return d.toLocaleDateString("en-GB", { weekday: "long" });
  return d.toLocaleDateString("en-GB", { day: "numeric", month: "long", ...(d.getFullYear() !== now.getFullYear() && { year: "numeric" }) });
}
const WORDS = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
export const count = (n, one, many = one + "s") => `${WORDS[n] ?? n} ${n === 1 ? one : many}`;
export const cap = s => s && s[0].toUpperCase() + s.slice(1);
export const short = when => cap(day(when)).replace(/^(\d+ \w{3})\w*/, "$1"); // Today, Tuesday, 9 Dec
/* ---- a time with its frames, as the core has it (`timecode` and `read_time` of ac-core) ---- */
function rate(fps) { // frames to a second of the clock, the exact rate, and names left out each minute
  const whole = Math.max(1, Math.round(fps)), exact = fps < whole - 0.005 ? (whole * 1000) / 1001 : whole;
  return [whole, exact, exact < whole ? { 30: 2, 60: 4 }[whole] ?? 0 : 0];
}
export function timecode(secs, fps) { // 01:02:03:12
  const [whole, exact, drop] = rate(fps), two = n => String(n).padStart(2, "0");
  let n = Math.round(Math.max(0, secs) * exact);
  if (drop) { const ten = whole * 600 - drop * 9, rest = n % ten; n += drop * 9 * Math.floor(n / ten) + drop * Math.floor(Math.max(0, rest - drop) / (whole * 60 - drop)); }
  const s = Math.floor(n / whole);
  return `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}${drop ? ";" : ":"}${two(n % whole)}`;
}
// Seconds, 1:02.5, 1:02:03, 01:02:03:12, and +12 or -12 frames on from `now`; null for what is no time.
export function readTime(text, fps, now = 0) {
  const [whole, exact, drop] = rate(fps); text = text.trim();
  if (/^[+-]/.test(text)) {
    const by = text.slice(1), d = /[:.]/.test(by) ? readTime(by, fps) : /^\s*\d+$/.test(by) ? +by / exact : null;
    return d == null ? null : Math.max(0, now + (text[0] === "-" ? -d : d));
  }
  const parts = text.split(/[:;]/).map(p => p.trim().replace(",", "."));
  if (parts.length > 4 || !parts.every(p => (parts.length === 4 ? /^\d+$/ : /^(\d+\.?\d*|\.\d+)$/).test(p))) return null;
  if (parts.length < 4) return parts.reduce((s, p) => s * 60 + +p, 0);
  const [h, m, s, f] = parts.map(Number), minutes = h * 60 + m;
  if (f >= whole || s > 59 || minutes > 60000) return null;
  return Math.max(0, (minutes * 60 + s) * whole + f - drop * (minutes - Math.floor(minutes / 10))) / exact;
}
