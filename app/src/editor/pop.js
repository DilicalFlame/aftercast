// Boxes over the page: one at a time, gone at a click elsewhere.
import { esc } from "./core.svelte.js";
import { PATHS } from "./Icon.svelte";

// The picture beside a menu's item, told by the words it begins with.
const PICTURES = [["split", /^Split|^Cut in two/], ["duplicate", /^Duplicate|^Copy/], ["trash", /^Delete|^Remove|^Take .* out|^Forget/], ["replace", /^Replace|again$|^Find/],
  ["transition", /^Transition/], ["clip", /^Settings|^Properties|^Set /], ["play", /^Play|^Hear/], ["chat", /^Ask/], ["star", /^Save|^Keep|^Favourite|^Mark/],
  ["text", /^Title|^Text|^Rewrite|^Write/], ["media", /^Add|^Put|^Picture/], ["reverse", /^Reverse|^Restore|^Undo/], ["videos", /video/i], ["overlays", /track|layer/i]];
const picture = label => { const hit = PICTURES.find(([, r]) => r.test(label.replace(/^● /, ""))); return `<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${hit ? `<path d="${PATHS[hit[0]]}"/>` : ""}</svg>`; };

let cur = null;
export function closePop() { const c = cur; cur = null; c?.close(); }
export const popOpen = cls => !!cur && (!cls || cur.el.classList.contains(cls));

// `fill` puts something into the box before it is placed, and may return what to do when it closes.
export function float(html, cls, where, fill) {
  closePop();
  const el = document.createElement("div"); el.className = "pop " + cls; el.innerHTML = html; document.body.append(el);
  const gone = fill?.(el);
  const [x, y] = where(el);
  el.style.left = Math.max(8, Math.min(innerWidth - el.offsetWidth - 8, x)) + "px";
  el.style.top = Math.max(8, Math.min(innerHeight - el.offsetHeight - 8, y)) + "px";
  el.addEventListener("pointerdown", e => { if (!e.target.matches("input, select")) e.preventDefault(); }); // the focus stays where it was
  const away = e => { if (!el.contains(e.target)) closePop(); };
  setTimeout(() => { if (cur?.el === el) document.addEventListener("pointerdown", away); });
  cur = { el, close() { document.removeEventListener("pointerdown", away); el.remove(); gone?.(); } };
  return el;
}
export function pop(anchor, html, on) {
  const r = anchor.getBoundingClientRect();
  const el = float(html, "", el => [r.left + r.width / 2 - el.offsetWidth / 2, r.bottom + el.offsetHeight + 8 > innerHeight ? r.top - el.offsetHeight - 6 : r.bottom + 6]);
  el.addEventListener("click", e => { const b = e.target.closest("button"); if (b && on) { on(b.dataset.v); closePop(); } });
}
export function menu(e, items) { // items: [label, what it does, its key], "-" for a rule, false for none
  items = items.filter(Boolean).filter((it, i, all) => it !== "-" || (i > 0 && i < all.length - 1 && all[i - 1] !== "-"));
  if (!items.length) return;
  const el = float(items.map((it, i) => it === "-" ? "<hr>" : `<button data-i="${i}"${/^(Delete|Remove|Forget)/.test(it[0]) ? ' class="danger"' : ""}>${picture(it[0])}<span>${esc(it[0])}</span>${it[2] ? `<kbd>${it[2]}</kbd>` : ""}</button>`).join(""), "menu", () => [e.clientX, e.clientY]);
  el.addEventListener("click", ev => { const b = ev.target.closest("button"); if (b) { closePop(); items[+b.dataset.i][1](); } });
}
