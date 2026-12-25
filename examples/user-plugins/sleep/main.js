import ac from "/sdk/aftercast.js";
import { el, row } from "/sdk/ui.js";

const root = document.getElementById("ac-frame");
let p = ac.params.get();
let counts = {};
// The host keeps the count (it survives this page being redrawn); the command is a
// [bot.commands] entry, e.g. sleep = { text = "", reply = "overlay" } (no text: silent in chat).
const t = el("span", ac.seg ? "seg-value" : "num", "");
root.replaceChildren(ac.seg ? t : row("sleep", "Sleep", t));
const draw = () => {
  const n = counts[(p.command || "sleep").toLowerCase()] || 0;
  t.textContent = n ? p.text.replace("{n}", n) : p.zero_text;
};
ac.params.subscribe((v) => { p = v; draw(); });
ac.state("tally").subscribe((m) => { counts = (m && m.data && m.data.counts) || {}; draw(); });
