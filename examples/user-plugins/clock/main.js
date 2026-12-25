import ac from "/sdk/aftercast.js";
import { el, row } from "/sdk/ui.js";

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const SEP = { "/": "/", "-": "-", ".": ".", ":": ":", space: " ", none: "" };
const JOIN = { space: " ", "new line": "\n" };
const SECONDS = { "1 second": 1, "5 seconds": 5, "10 seconds": 10, "30 seconds": 30, "1 minute": 60 };
const root = document.getElementById("ac-frame");

const text = (p) => {
  const now = new Date();
  let z = now;
  // The wall clock of another zone, read back as a local date (a bad zone name: this computer's).
  if (p.timezone) try { z = new Date(now.toLocaleString("en-US", { timeZone: p.timezone })); } catch {}
  const pad = (n, on) => (on ? String(n).padStart(2, "0") : String(n));
  const named = p.month_style !== "number";
  const month = p.month_style === "number" ? pad(z.getMonth() + 1, p.pad_date)
    : p.month_style === "short name" ? MONTHS[z.getMonth()].slice(0, 3) : MONTHS[z.getMonth()];
  const part = {
    DD: pad(z.getDate(), p.pad_date), MM: month,
    YYYY: p.year_style === "2 digits" ? String(z.getFullYear()).slice(-2) : String(z.getFullYear()),
  };
  let date = p.date_order.split(" ").map((k) => part[k]).join(named ? " " : SEP[p.date_sep]);
  if (p.weekday !== "none") {
    const day = DAYS[z.getDay()];
    date = `${p.weekday === "short" ? day.slice(0, 3) : day}, ${date}`;
  }
  let h = z.getHours();
  const twelve = p.hours === "12 hour";
  const ap = h < 12 ? "AM" : "PM";
  if (twelve) h = h % 12 || 12;
  const sep = SEP[p.time_sep];
  let time = [pad(h, p.pad_hour), pad(z.getMinutes(), true), ...(p.show_seconds ? [pad(z.getSeconds(), true)] : [])].join(sep);
  if (twelve && p.am_pm) time += ` ${ap}`;
  if (p.show_tz) {
    try {
      const tz = new Intl.DateTimeFormat("en-US", { timeZone: p.timezone || undefined, timeZoneName: "short" })
        .formatToParts(now).find((x) => x.type === "timeZoneName");
      if (tz) time += ` ${tz.value}`;
    } catch {}
  }
  const bits = [p.show_date && date, p.show_time && time].filter(Boolean);
  if (p.time_first) bits.reverse();
  return `${p.prefix || ""}${bits.join(JOIN[p.joiner] ?? p.joiner)}${p.suffix || ""}`;
};

// In the status bar (ac.seg) the bar draws the label: this page is just the value.
const t = el("span", ac.seg ? "seg-value" : "num", "");
t.style.whiteSpace = "pre";
root.replaceChildren(ac.seg ? t : row("clock", "Clock", t));
let timer;
ac.params.subscribe((p) => {
  const draw = () => (t.textContent = text(p));
  draw();
  clearInterval(timer);
  timer = setInterval(draw, (SECONDS[p.refresh] || 5) * 1000);
});
