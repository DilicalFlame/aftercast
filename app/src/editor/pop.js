// Boxes over the page: one at a time, gone at a click elsewhere.
import { menu as open } from "../ui/Menu.svelte";

let cur = null, pressed = null;
// The press on its own button closes a box: the click after it must not open it again.
document.addEventListener("pointerdown", () => (pressed = cur?.anchor), true);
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
  const again = pressed === anchor; pressed = null;
  if (again) return closePop();
  const r = anchor.getBoundingClientRect();
  const el = float(html, "", el => [r.left + r.width / 2 - el.offsetWidth / 2, r.bottom + el.offsetHeight + 8 > innerHeight ? r.top - el.offsetHeight - 6 : r.bottom + 6]);
  cur.anchor = anchor;
  el.addEventListener("click", e => { const b = e.target.closest("button"); if (b && on) { on(b.dataset.v); closePop(); } });
}
// items: [label, what it does, its key, whether it is the one that holds], "-" for a rule, false for none.
export function menu(e, items, o) {
  items = items.filter(Boolean).filter((it, i, all) => it !== "-" || (i > 0 && i < all.length - 1 && all[i - 1] !== "-"));
  if (!items.length) return;
  closePop();
  open({ type: e.type, detail: e.detail, currentTarget: e.currentTarget, clientX: e.clientX, clientY: e.clientY, preventDefault() {}, stopPropagation() {} },
    items.map(it => (it === "-" ? null : [it[0], it[1], { key: it[2], on: it[3], bad: /^(Delete|Remove|Forget|Clear)/.test(it[0]) }])), o);
}
