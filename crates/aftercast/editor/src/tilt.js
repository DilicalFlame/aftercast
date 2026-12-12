// A flat picture seen turned in space: `ax` degrees about its level axis (the top goes away),
// `ay` about its upright one (the right goes away). Every pixel of the new picture is read
// back from the flat one, so there are no seams.
export function corners(w, h, ax, ay) {
  const a = (ax * Math.PI) / 180, b = (ay * Math.PI) / 180, d = 1.6 * Math.max(w, h);
  // Flat (x, y, 1) from the middle, to (u·q, v·q, q) on the screen.
  const m = [d * Math.cos(b), 0, 0, d * Math.sin(a) * Math.sin(b), d * Math.cos(a), 0, Math.cos(a) * Math.sin(b), -Math.sin(a), d];
  const on = (x, y) => { const q = m[6] * x + m[7] * y + m[8]; return [(m[0] * x + m[1] * y) / q, (m[3] * x + m[4] * y) / q]; };
  return { m, on, at: [on(-w / 2, -h / 2), on(w / 2, -h / 2), on(w / 2, h / 2), on(-w / 2, h / 2)] };
}
function inverse([a, b, c, d, e, f, g, h, i]) { // to a factor, which does not matter here
  return [e * i - f * h, c * h - b * i, b * f - c * e, f * g - d * i, a * i - c * g, c * d - a * f, d * h - e * g, b * g - a * h, a * e - b * d];
}
export function warp(src, ax, ay) { // RGBA { data, width, height } in, the same out
  const { width: W, height: H, data: s } = src, { m, at } = corners(W, H, ax, ay), n = inverse(m);
  const reach = k => Math.ceil(Math.max(...at.map(p => Math.abs(p[k]))));
  const w = 2 * reach(0), h = 2 * reach(1), data = new Uint8ClampedArray(w * h * 4);
  for (let v = 0, o = 0; v < h; v++) for (let u = 0; u < w; u++, o += 4) {
    const U = u + 0.5 - w / 2, V = v + 0.5 - h / 2, q = n[6] * U + n[7] * V + n[8];
    const x = (n[0] * U + n[1] * V + n[2]) / q + W / 2 - 0.5, y = (n[3] * U + n[4] * V + n[5]) / q + H / 2 - 0.5;
    if (x <= -1 || y <= -1 || x >= W || y >= H) continue;
    // Four pixels round it, weighed by how near and how opaque.
    const x0 = Math.floor(x), y0 = Math.floor(y), fx = x - x0, fy = y - y0;
    let r = 0, g = 0, b = 0, al = 0;
    for (let k = 0; k < 4; k++) {
      const i = x0 + (k & 1), j = y0 + (k >> 1);
      if (i < 0 || j < 0 || i >= W || j >= H) continue;
      const p = (j * W + i) * 4, part = (k & 1 ? fx : 1 - fx) * (k >> 1 ? fy : 1 - fy) * s[p + 3];
      r += s[p] * part; g += s[p + 1] * part; b += s[p + 2] * part; al += part;
    }
    if (al) { data[o] = r / al; data[o + 1] = g / al; data[o + 2] = b / al; data[o + 3] = al; }
  }
  return { data, width: w, height: h };
}
