// Transitions, moves and looks as the render makes them, and the names people use for them.

/* ---- transitions and moves, as the render makes them ---- */
const LEN = { whip: 0.3, push: 0.6, cover: 0.6, reveal: 0.6, wipe: 0.5, zoom: 0.5, flash: 0.4, dip: 0.6, iris: 0.6, blur: 0.5, slice: 0.5, dissolve: 0.6 };
export function trans(name) { // { kind, dir, d } or null for a cut
  if (!name) return null;
  const [k, l] = name.trim().split(/\s+/), [kind, dir] = k.split("-");
  if (!(kind in LEN)) return null;
  return { name: k, kind, dir: dir || "", d: Math.max(0.05, Math.min(3, parseFloat(l) || LEN[kind])) };
}
export const MOVES = ["none", "in", "out", "left", "right", "up", "down"];
export const ZOOM = 0.12;
// The view over a picture `p` (0 to 1) through its time on screen: CSS for the picture.
export function moved(m, p) {
  const Z = 1 + ZOOM, c = (0.5 - p) * (1 - 1 / Z) * 100;
  switch (m) {
    case "in": return `scale(${1 + ZOOM * p})`;
    case "out": return `scale(${1 + ZOOM * (1 - p)})`;
    case "left": return `scale(${Z}) translateX(${-c}%)`;
    case "right": return `scale(${Z}) translateX(${c}%)`;
    case "up": return `scale(${Z}) translateY(${-c}%)`;
    case "down": return `scale(${Z}) translateY(${c}%)`;
    default: return "";
  }
}
/* ---- names people use for what the renderer calls otherwise ---- */
export const WAYS = { cut: "Cut", dissolve: "Dissolve", dip: "Dip", flash: "Flash", push: "Slide", whip: "Whip", zoom: "Zoom", match: "Match", blur: "Blur", cover: "Cover", reveal: "Uncover", wipe: "Wipe", iris: "Circle", slice: "Slices" };
export const wayOf = into => WAYS[trans(into)?.kind ?? (into || "cut").split(/[- ]/)[0]] ?? into;
export const MOVED = { none: "Stays still", in: "Slowly closer", out: "Slowly away", left: "To the left", right: "To the right", up: "Upwards", down: "Downwards" };
export const LOOKS = [["As it is", null], ["Bright", { brightness: 1.12, saturation: 1.05 }], ["Strong", { contrast: 1.15, saturation: 1.25 }], ["Faded", { contrast: 0.85, saturation: 0.75, brightness: 1.05 }], ["Dark", { brightness: 0.75, contrast: 1.1 }], ["Black and white", { saturation: 0 }], ["Soft", { blur: 4 }]];
export const lookOf = g => LOOKS.find(([, x]) => JSON.stringify(Object.entries(x ?? {}).sort()) === JSON.stringify(Object.entries(g ?? {}).sort()))?.[0] ?? "Your own";
