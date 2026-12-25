import ac from "/sdk/aftercast.js";
import { el, row } from "/sdk/ui.js";

const root = document.getElementById("ac-frame");
let p = ac.params.get();
let counts = {};
let until = 0; // when the quack ends (ms); the editor's sample stays up
const t = el("span", ac.seg ? "seg-value" : "num", "");
root.replaceChildren(ac.seg ? t : row("duck", "Duck", t));
const draw = () => {
  const quacking = until > Date.now();
  const n = counts[(p.command || "duck").toLowerCase()] || 0;
  t.textContent = quacking ? `${p.idle} ${p.reaction}`.trim() : p.show_count && n ? `${p.idle} ${n}` : p.idle;
  t.classList.toggle("hop", quacking && p.animation === "hop");
};
ac.params.subscribe((v) => { p = v; draw(); });
ac.state("tally").subscribe((m) => { counts = (m && m.data && m.data.counts) || {}; draw(); });
ac.on("command", (m) => {
  const d = m.data || {};
  if ((d.name || "").toLowerCase() !== (p.command || "duck").toLowerCase()) return;
  until = ac.mode === "live" ? Date.now() + p.seconds * 1000 : Infinity;
  draw();
  if (ac.mode === "live") setTimeout(draw, p.seconds * 1000 + 50);
});
