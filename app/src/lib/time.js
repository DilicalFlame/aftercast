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
