// A row of choices too long for its place (.strip) moves sideways: with the wheel over it, and
// to show the whole of what is clicked at its edge.
addEventListener("wheel", e => {
  const el = e.target.closest?.(".strip"); if (!el || e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  const was = el.scrollLeft; el.scrollLeft += e.deltaY;
  if (el.scrollLeft !== was) e.preventDefault(); // at its end the panel behind it scrolls
}, { passive: false });
addEventListener("click", e => {
  const b = e.target.closest?.(".strip > button"), el = b?.parentElement; if (!el) return;
  const r = b.getBoundingClientRect(), a = el.getBoundingClientRect();
  if (r.left < a.left + 30) el.scrollBy({ left: r.left - a.left - 40, behavior: "smooth" });
  else if (r.right > a.right - 30) el.scrollBy({ left: r.right - a.right + 40, behavior: "smooth" });
});
