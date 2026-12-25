import ac from "/sdk/aftercast.js";
import { el, row } from "/sdk/ui.js";

const root = document.getElementById("ac-frame");
let p = ac.params.get();
ac.params.subscribe((v) => (p = v));

const draw = (author, back) => {
  const name = p.name_case === "UPPER" ? author.toUpperCase() : author;
  const text = (back ? p.message_back : p.message).replace("{name}", name);
  const msg = el("span", ac.seg ? "seg-value" : "text", `${p.prefix || ""}${text}`.trim());
  msg.dataset.anim = p.animation;
  root.replaceChildren(ac.seg ? msg : row("welcome", "Welcome", msg));
};

// Welcomes queue up and show one after the other; the editor's sample stays up so it can be placed.
const queue = [];
let showing = false;
const next = () => {
  const m = queue.shift();
  if (!m) { showing = false; return; }
  showing = true;
  draw(m.author, m.returning && p.returning === "say welcome back");
  setTimeout(() => { root.replaceChildren(); setTimeout(next, 300); }, p.seconds * 1000);
};
ac.on("welcome", (m) => {
  const d = m.data || {};
  if (!d.author) return;
  if (ac.mode !== "live") return draw(d.author);
  if (d.returning && p.returning === "don't welcome") return;
  const ignored = (p.ignore || []).map((x) => x.toLowerCase());
  if (ignored.includes(d.author.toLowerCase())) return;
  if ((d.owner && p.skip_owner) || (d.moderator && p.skip_mods) || (d.supporter && p.skip_supporters)) return;
  if (queue.length < p.max_queue) queue.push(d);
  if (!showing) next();
});
