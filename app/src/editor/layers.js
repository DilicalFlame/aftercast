// Layers of an upright video: parts of the picture (cuts) placed in the frame. A layer's
// view may move over a stretch, from point to point: `from` at its start, `keys` between
// (each `at` a fraction of the stretch), `end` at its end.
export const lim = (v, a, b) => Math.max(a, Math.min(b, v)), r3 = v => +v.toFixed(3);
export const round = r => ({ x: r3(r.x), y: r3(r.y), w: r3(r.w), h: r3(r.h) });

const PROPS = { rotate: 0, bright: 0, sat: 1 }; // what a layer may have done to it, and what it is when nothing is
const sameRect = (a, b) => a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h;
const state = p => JSON.stringify([p.r, p.to, p.rotate, p.bright, p.sat]);

/** The points of a layer's movement, in order, each whole: `{at, r, to, ease, rotate, bright, sat}`
 * (r: the cut, to: the place). The first is at 0. What a key does not say is as at the point before. */
export function pts(l) {
  let last = { at: 0, r: l.from, to: l.to, ease: "smooth", rotate: l.rotate ?? 0, bright: l.bright ?? 0, sat: l.sat ?? 1 };
  const P = [last];
  for (const k of (l.keys ?? []).filter(k => k.at > 0 && k.at <= 1).sort((a, b) => a.at - b.at))
    P.push((last = { at: k.at, r: k.from, to: k.to ?? last.to, ease: k.ease ?? "smooth", rotate: k.rotate ?? last.rotate, bright: k.bright ?? last.bright, sat: k.sat ?? last.sat }));
  if (l.end && last.at < 1) P.push({ ...last, at: 1, r: l.end, ease: "smooth" }); // the short way to write a last point
  return P;
}
/** The layer with these points in place of its own. Only what changes along the way is written at the keys. */
export function withPts(l, list) {
  const P = [...list].sort((a, b) => a.at - b.at), first = P[0], { end, keys, rotate, bright, sat, ...rest } = l;
  const out = { ...rest, from: first.r, to: first.to }, varies = Object.keys(PROPS).filter(k => P.some(p => p[k] !== first[k])), slides = P.some(p => !sameRect(p.to, first.to));
  for (const k in PROPS) if (first[k] !== PROPS[k]) out[k] = first[k];
  if (P.length > 1) out.keys = P.slice(1).map(p => ({ at: r3(Math.min(p.at, 1)), from: p.r, ...(slides ? { to: p.to } : {}), ...(p.ease && p.ease !== "smooth" ? { ease: p.ease } : {}), ...Object.fromEntries(varies.map(k => [k, p[k]])) }));
  return out;
}
export const moving = l => { const P = pts(l); return P.some(p => state(p) !== state(P[0])); };
/** Whether the layer differs between two of its points. */
export const differ = (a, b) => state(a) !== state(b);
export const EASES = { smooth: u => u * u * (3 - 2 * u), linear: u => u, in: u => u * u, out: u => u * (2 - u), cut: () => 0 };
/** The layer at `p` (0 to 1) of the stretch, between its points as the export does: `{r, to, rotate, bright, sat}`. */
export function view(l, p) {
  const P = pts(l); let i = P.length - 1; while (i > 0 && P[i].at > p) i--;
  const a = P[i], b = P[i + 1]; if (!b) return a;
  const e = (EASES[b.ease] ?? EASES.smooth)(lim((p - a.at) / Math.max(b.at - a.at, 1e-6), 0, 1)), mix = (x, y) => x + (y - x) * e;
  const rect = (x, y) => ({ x: mix(x.x, y.x), y: mix(x.y, y.y), w: mix(x.w, y.w), h: mix(x.h, y.h) });
  return { r: rect(a.r, b.r), to: rect(a.to, b.to), rotate: mix(a.rotate, b.rotate), bright: mix(a.bright, b.bright), sat: mix(a.sat, b.sat) };
}
/** r in the shape of like, about its own middle, inside the picture. */
export const shaped = (r, like) => { const w = Math.min(r.w, 1, like.w / like.h), h = (w * like.h) / like.w; return { x: r3(lim(r.x + (r.w - w) / 2, 0, 1 - w)), y: r3(lim(r.y + (r.h - h) / 2, 0, 1 - h)), w: r3(w), h: r3(h) }; };
/** r as wide as w, in its shape, about its middle, inside the picture. */
export const sized = (r, w) => { const a = r.w / r.h; w = lim(w, 0.03, Math.min(1, a)); const h = w / a; return { x: r3(lim(r.x + (r.w - w) / 2, 0, 1 - w)), y: r3(lim(r.y + (r.h - h) / 2, 0, 1 - h)), w: r3(w), h: r3(h) }; };
/** All that a hidden layer cuts from the picture, wherever it moves: [x, y, w, h]. */
export const hidden = o => { const R = pts(o).map(p => p.r), x = Math.min(...R.map(r => r.x)), y = Math.min(...R.map(r => r.y)); return [x, y, Math.max(...R.map(r => r.x + r.w)) - x, Math.max(...R.map(r => r.y + r.h)) - y]; };
/** The upright frame as it will be, drawn on `g` (W by H) from the picture `pic`, layer by layer: `p` is how far
 * through the stretch (0 to 1), `total` how long the stretch plays, `x` where a plain frame is taken from. */
// The layers of an upright video that show in its stretch `i`; none: the plain window, or all of it.
export function shownIn(item, i) {
  const up = item.vertical, r = item.ranges[i]; if (!up || up.plain) return null;
  const own = r?.layers?.length ? r.layers : null, here = own ?? (up.layers ?? []).filter(l => !l.picked || r?.with?.includes(l.id));
  return here.length ? here : null;
}
// The colours of a picture as CSS has them.
export const colours = g => (g ? [["brightness", g.brightness], ["contrast", g.contrast], ["saturate", g.saturation]].filter(([, v]) => (v ?? 1) !== 1).map(([f, v]) => `${f}(${v})`).join(" ") : "");
export function paintUp(g, pic, W, H, up, layers, p, total, x) {
  const vw = pic.videoWidth, vh = pic.videoHeight;
  g.filter = "none"; g.fillStyle = "#000"; g.fillRect(0, 0, W, H);
  const fill = (sx, sy, sw, sh, dx, dy, dw, dh) => { // the part fills its place, cropped evenly to its shape
    if (sw / sh > dw / dh) { const w = (sh * dw) / dh; sx += (sw - w) / 2; sw = w; } else { const h = (sw * dh) / dw; sy += (sh - h) / 2; sh = h; }
    g.drawImage(pic, sx, sy, sw, sh, dx, dy, dw, dh);
    return [sx, sy, sw, sh];
  };
  if (layers) for (const l of layers) { // a layer that moves: from its first cut to its last, over the stretch
    const v = view(l, p), f = v.r, [dx, dy, dw, dh] = [v.to.x * W, v.to.y * H, v.to.w * W, v.to.h * H];
    const secs = p * total; // it appears and goes at the ends of the stretch
    g.save(); g.globalAlpha = lim(Math.min(l.fade_in ? secs / l.fade_in : 1, l.fade_out ? (total - secs) / l.fade_out : 1), 0, 1);
    g.beginPath(); g.rect(dx, dy, dw, dh); g.clip();
    if (v.rotate) { g.translate(dx + dw / 2, dy + dh / 2); g.rotate((v.rotate * Math.PI) / 180); g.translate(-dx - dw / 2, -dy - dh / 2); }
    g.filter = [v.bright ? `brightness(${1 + v.bright})` : "", v.sat !== 1 ? `saturate(${v.sat})` : "", l.blur ? `blur(${l.blur / 2}px)` : ""].join(" ").trim() || "none"; // near what the export does
    const [sx, sy, sw, sh] = fill(f.x * vw, f.y * vh, f.w * vw, f.h * vh, dx, dy, dw, dh);
    g.filter = "none";
    for (const o of layers) { // what is only in another layer is painted over here, as the export does: a strip from beside it, stretched
      if (o === l || !o.only) continue;
      const [hx, hy, hw, hh] = hidden(o).map((v, i) => v * (i % 2 ? vh : vw));
      const strip = hx >= 8 ? [hx - 7, hy, 6, hh] : hx + hw + 8 <= vw ? [hx + hw + 1, hy, 6, hh] : hy >= 8 ? [hx, hy - 7, hw, 6] : null;
      if (!strip) continue;
      g.save(); g.beginPath(); g.rect(dx, dy, dw, dh); g.clip(); g.filter = "blur(3px)";
      g.drawImage(pic, ...strip, dx + ((hx - sx) / sw) * dw, dy + ((hy - sy) / sh) * dh, (hw / sw) * dw, (hh / sh) * dh);
      g.restore();
    }
    g.restore();
  }
  else if (up.fit) { g.filter = "blur(18px)"; fill(0, 0, vw, vh, -20, -20, W + 40, H + 40); g.filter = "none"; const h = (W * vh) / vw; g.drawImage(pic, 0, (H - h) / 2, W, h); }
  else { const sw = (vh * 9) / 16; g.drawImage(pic, (vw - sw) * x, 0, sw, vh, 0, 0, W, H); }
}
