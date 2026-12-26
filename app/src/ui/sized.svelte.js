// A size that is dragged, kept on this computer. What was asked for is remembered as it was, so
// a small window makes it smaller only while the window is small. `first` and `max` may be functions.
export function sized(name, first, min, max) {
  let want = $state(+localStorage.getItem("size." + name) || 0);
  const of = v => (typeof v === "function" ? v() : v), held = v => Math.round(Math.max(min, Math.min(of(max), v)));
  return {
    get now() { return held(want || of(first)); },
    set now(v) { want = held(v); localStorage.setItem("size." + name, want); },
    reset() { want = 0; localStorage.removeItem("size." + name); },
  };
}
