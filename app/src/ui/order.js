// The tabs in the order they were put. One that is new since stands after the neighbour it came
// with, and one that is not there now keeps its place for when it is again.
export function sorted(tabs, kept) {
  const out = kept.map(id => tabs.find(t => t.id === id)).filter(Boolean);
  tabs.forEach((t, i) => { if (!out.includes(t)) out.splice(out.indexOf(tabs[i - 1]) + 1, 0, t); });
  return out;
}
