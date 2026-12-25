import ac from "/sdk/aftercast.js";
import { el, row } from "/sdk/ui.js";

const root = document.getElementById("ac-frame");
let p = ac.params.get();
let sys = {};
const two = (n) => String(n).padStart(2, "0");

// The moment to count from, in ms; null when there is none (yet).
const start = () => {
  if (p.source === "desktop uptime") return sys.boot_ms ?? null;
  if (p.source === "stream uptime") return sys.live_since_ms ?? null;
  const s = (p.since || "").trim();
  // "07:30": the last time the clock showed that; or a full "2026-12-18 07:30".
  const hm = s.match(/^(\d{1,2}):(\d{2})$/);
  if (hm) {
    const t = new Date();
    t.setHours(+hm[1], +hm[2], 0, 0);
    if (t > Date.now()) t.setDate(t.getDate() - 1);
    return t.getTime();
  }
  const t = Date.parse(s.replace(" ", "T"));
  return Number.isNaN(t) ? null : t;
};

const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const format = (secs) => {
  let h = Math.floor(secs / 3600), d = 0;
  const m = Math.floor((secs % 3600) / 60), s = Math.floor(secs % 60);
  if (p.days && h >= 24) { d = Math.floor(h / 24); h %= 24; }
  const withS = p.format.includes("10s") || p.format.endsWith(":10");
  if (p.format.startsWith("19:")) {
    return `${d ? `${d}d ` : ""}${d ? two(h) : h}:${two(m)}${withS ? `:${two(s)}` : ""}`;
  }
  const words = p.format.includes("hours");
  // Units from the largest that is not zero, the minutes always.
  const parts = [[d, "d", "day"], [h, "h", "hour"], [m, "m", "minute"], ...(withS ? [[s, "s", "second"]] : [])];
  const from = Math.min(parts.findIndex((x) => x[0] > 0) < 0 ? 2 : parts.findIndex((x) => x[0] > 0), 2);
  return parts.slice(from).map(([n, a, w]) => (words ? plural(n, w) : `${n}${a}`)).join(" ");
};

const text = () => {
  const t = start();
  if (t === null) return { text: p.source === "stream uptime" ? p.not_live_text : p.source === "desktop uptime" ? "?" : "set a time", warn: false };
  const secs = Math.max(0, (Date.now() - t) / 1000);
  return { text: `${p.prefix || ""}${format(secs)}${p.suffix || ""}`, warn: p.warn_after_hours > 0 && secs >= p.warn_after_hours * 3600 };
};

// In the status bar (ac.seg) the bar draws the label: this page is just the value.
const t = el("span", ac.seg ? "seg-value" : "num", "");
root.replaceChildren(ac.seg ? t : row("awake", "Awake", t));
const draw = () => {
  const v = text();
  t.textContent = v.text;
  t.classList.toggle("warn", v.warn);
};
let timer;
const restart = () => {
  draw();
  clearInterval(timer);
  timer = setInterval(draw, Math.max(1, p.refresh_s || 5) * 1000);
};
ac.params.subscribe((v) => { p = v; restart(); });
ac.state("system").subscribe((m) => { sys = (m && m.data) || {}; draw(); });
