// Where layers are on the picture, 1920 by 1080 whatever the size of OBS's own canvas. A box is
// { cx, cy, w, h, r }: its middle, its size and how far it is turned, as it is seen. An overlay's
// frame and a source of OBS are both read into one and put back from one, so that everything
// that moves a layer works for both.
const RAD = Math.PI / 180;
export const LIMITS = { x: [-1920, 3840], y: [-1080, 2160], width: [20, 3840], height: [20, 2160], size: [10, 400], rotate: [-180, 180], opacity: [0, 100] };
export const clamp = (f, v) => Math.min(LIMITS[f][1], Math.max(LIMITS[f][0], Math.round(v) || 0));
const r1 = v => Math.round(v * 10) / 10;
const turn = (deg, x, y) => { const c = Math.cos(deg * RAD), s = Math.sin(deg * RAD); return [x * c - y * s, x * s + y * c]; };
const round = r => ((((r + 180) % 360) + 360) % 360) - 180;

export function frameBox(f) {
  const w = f.width * f.size / 100, h = f.height * f.size / 100;
  return { cx: f.x + w / 2, cy: f.y + h / 2, w, h, r: f.rotate };
}
// `scale`: what is in it grows with it; else only the frame gets wider or higher.
export function toFrame(f, b, scale = false) {
  const now = frameBox(f), size = scale ? clamp("size", f.size * b.w / now.w) : f.size;
  const width = scale ? f.width : clamp("width", b.w * 100 / size), height = scale ? f.height : clamp("height", b.h * 100 / size);
  return { width, height, size, rotate: clamp("rotate", round(b.r)), x: clamp("x", b.cx - width * size / 200), y: clamp("y", b.cy - height * size / 200) };
}

// A source: `u` of our pixels are one of OBS's. OBS turns it about its alignment point, and a
// negative scale (a mirrored camera) makes it reach the other way from there.
function anchor(i) {
  let ax = i.alignment & 1 ? 0 : i.alignment & 2 ? 1 : 0.5, ay = i.alignment & 4 ? 0 : i.alignment & 8 ? 1 : 0.5;
  if (!i.bounds) { if (i.scale_x < 0) ax = 1 - ax; if (i.scale_y < 0) ay = 1 - ay; }
  return [0.5 - ax, 0.5 - ay];
}
const seen = i => i.source_w > 0 && i.source_h > 0
  ? [Math.max(1, i.source_w - i.crop[0] - i.crop[1]), Math.max(1, i.source_h - i.crop[2] - i.crop[3])]
  : [Math.abs(i.width / i.scale_x) || 1, Math.abs(i.height / i.scale_y) || 1];
export function itemBox(i, u = 1) {
  const [sw, sh] = seen(i), [ox, oy] = anchor(i);
  const w = i.bounds ? Math.abs(i.bounds_w) : sw * Math.abs(i.scale_x), h = i.bounds ? Math.abs(i.bounds_h) : sh * Math.abs(i.scale_y);
  const [dx, dy] = turn(i.rotation, ox * w, oy * h);
  return { cx: (i.x + dx) * u, cy: (i.y + dy) * u, w: w * u, h: h * u, r: round(i.rotation) };
}
export function toItem(i, b, u = 1) {
  const w = b.w / u, h = b.h / u, [ox, oy] = anchor(i), [dx, dy] = turn(b.r, ox * w, oy * h), [sw, sh] = seen(i);
  const at = { x: r1(b.cx / u - dx), y: r1(b.cy / u - dy), rotation: r1((b.r + 360) % 360) };
  return i.bounds ? { ...at, bounds_w: Math.round(w), bounds_h: Math.round(h) }
    : { ...at, scale_x: Math.sign(i.scale_x || 1) * w / sw, scale_y: Math.sign(i.scale_y || 1) * h / sh };
}
// Mirrored where it is.
export const flip = (i, across, u = 1) => {
  if (i.bounds) return null;
  const other = across ? { ...i, scale_x: -i.scale_x } : { ...i, scale_y: -i.scale_y };
  return toItem(other, itemBox(i, u), u);
};
// Cuts from the side a handle is on; what is left stays where it is. The first press is `i`.
export function crop(i, hx, hy, dx, dy, u = 1) {
  if (i.bounds || !(i.source_w > 0)) return null;
  const b = itemBox(i, u), [lx, ly] = turn(-i.rotation, dx / u, dy / u), sx = Math.abs(i.scale_x) || 1, sy = Math.abs(i.scale_y) || 1, c = [...i.crop];
  const cut = (side, other, whole, by) => { const was = c[side]; c[side] = Math.round(Math.max(0, Math.min(whole - c[other] - 8, was + by))); return c[side] - was; };
  const left = i.scale_x < 0 ? 1 : 0, top = i.scale_y < 0 ? 3 : 2;
  let mx = 0, my = 0;
  if (hx < 0) mx = cut(left, 1 - left, i.source_w, lx / sx) * sx; if (hx > 0) mx = -cut(1 - left, left, i.source_w, -lx / sx) * sx;
  if (hy < 0) my = cut(top, 5 - top, i.source_h, ly / sy) * sy; if (hy > 0) my = -cut(5 - top, top, i.source_h, -ly / sy) * sy;
  const [ox, oy] = turn(i.rotation, mx / 2, my / 2);
  return { crop: c, ...toItem({ ...i, crop: c }, { ...b, cx: b.cx + ox * u, cy: b.cy + oy * u, w: b.w - narrower(mx, hx) * u, h: b.h - narrower(my, hy) * u }, u) };
}
const narrower = (moved, side) => (side < 0 ? moved : -moved);

// How far a turned box reaches from its middle.
export function reach(b) {
  const c = Math.abs(Math.cos(b.r * RAD)), s = Math.abs(Math.sin(b.r * RAD));
  return [(c * b.w + s * b.h) / 2, (s * b.w + c * b.h) / 2];
}
export function union(boxes) {
  const at = boxes.map(b => { const [x, y] = reach(b); return [b.cx - x, b.cy - y, b.cx + x, b.cy + y]; });
  const l = Math.min(...at.map(a => a[0])), t = Math.min(...at.map(a => a[1])), r = Math.max(...at.map(a => a[2])), m = Math.max(...at.map(a => a[3]));
  return { cx: (l + r) / 2, cy: (t + m) / 2, w: r - l, h: m - t, r: 0 };
}
// A handle pulled by dx, dy: the side across from it stays. `even` keeps the shape.
export function resize(b, hx, hy, dx, dy, even) {
  const [lx, ly] = turn(-b.r, dx, dy);
  let w = Math.max(8, b.w + hx * lx), h = Math.max(8, b.h + hy * ly);
  if (even) {
    const f = hx && hy ? Math.max(8 / b.w, 8 / b.h, (w / b.w + h / b.h) / 2) : hx ? w / b.w : h / b.h;
    w = b.w * f; h = b.h * f;
  }
  const [ox, oy] = turn(b.r, hx * (w - b.w) / 2, hy * (h - b.h) / 2);
  return { ...b, cx: b.cx + ox, cy: b.cy + oy, w, h };
}
// The shift that brings one of `points` onto the nearest of `targets`, if one is near.
export function pull(points, targets, near) {
  let best = null;
  for (const p of points) for (const t of targets) if (Math.abs(t - p) < near && (best === null || Math.abs(t - p) < Math.abs(best))) best = t - p;
  return best;
}
export const met = (points, targets) => points.filter(p => targets.some(t => Math.abs(t - p) < 0.6));

const WHOLE = { cx: 960, cy: 540, w: 1920, h: 1080, r: 0 };
// To an edge or the middle: of the picture, or with several of the box around them.
export function align(boxes, how) {
  const f = boxes.length > 1 ? union(boxes) : WHOLE;
  return boxes.map(b => {
    const [x, y] = reach(b), to = { ...b };
    if (how === "left") to.cx = f.cx - f.w / 2 + x; if (how === "right") to.cx = f.cx + f.w / 2 - x; if (how === "center") to.cx = f.cx;
    if (how === "top") to.cy = f.cy - f.h / 2 + y; if (how === "bottom") to.cy = f.cy + f.h / 2 - y; if (how === "middle") to.cy = f.cy;
    return to;
  });
}
// The same space between each two of them.
export function spread(boxes, across) {
  const at = across ? "cx" : "cy", half = b => reach(b)[across ? 0 : 1];
  const line = [...boxes].sort((a, b) => a[at] - b[at]), first = line[0], last = line.at(-1);
  const room = last[at] + half(last) - first[at] + half(first), gap = (room - line.reduce((n, b) => n + 2 * half(b), 0)) / (line.length - 1);
  let from = first[at] - half(first);
  const to = new Map(line.map(b => { const next = { ...b, [at]: from + half(b) }; from += 2 * half(b) + gap; return [b, next]; }));
  return boxes.map(b => to.get(b));
}
// Over the whole picture: all of it seen, or nothing left free.
export function cover(b, how) {
  const f = (how === "fit" ? Math.min : Math.max)(1920 / b.w, 1080 / b.h);
  return { ...WHOLE, r: b.r, ...(how !== "stretch" && { w: b.w * f, h: b.h * f }) };
}
