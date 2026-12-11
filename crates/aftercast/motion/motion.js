// aftercast motion kit: what an animation page needs, as plain functions on a 2D canvas.
// A page calls M.run({ total, draw(c, t), beats }) and keeps the contract render.mjs reads:
// renderAt(t), TOTAL, SIZE, EVENTS, ready. Everything is a function of t: no clock, no
// Math.random (use M.rand), so frame 100 is the same frame every time it is drawn.
const M = (() => {
  const q = new URLSearchParams(location.search);
  const SCALE = parseFloat(q.get("scale") || "1");
  const TAU = Math.PI * 2;

  // ---- numbers ----
  const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
  const lerp = (a, b, k) => a + (b - a) * k;
  /** 0 before a, 1 after b, linear between. */
  const prog = (t, a, b) => clamp((t - a) / (b - a));
  const ease = {
    linear: k => clamp(k),
    outCubic: k => 1 - (1 - clamp(k)) ** 3,
    inCubic: k => clamp(k) ** 3,
    inOutCubic: k => ((k = clamp(k)), k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2),
    /** Fast, then slow for a long time: the opening pull back. */
    outExpo: k => ((k = clamp(k)), k === 1 ? 1 : 1 - 2 ** (-10 * k)),
    /** For fades: symmetric, never snaps at either end. */
    inOutSine: k => -(Math.cos(Math.PI * clamp(k)) - 1) / 2,
    /** A small overshoot: objects only, never type. */
    outBack: (k, s = 1.4) => ((k = clamp(k) - 1), 1 + (s + 1) * k ** 3 + s * k ** 2),
  };
  /** A seeded number in [0, 1): the same for the same (a, b), every render. */
  const rand = (a, b = 0) => { const x = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return x - Math.floor(x); };
  /** Posterised time: n poses a second (8 to 12 reads hand made; render at 24 fps). */
  const pose = (t, n) => (n ? Math.floor(t * n + 1e-6) / n : t);

  // ---- the stage ----
  let W = 1920, H = 1080, cv, ctx;
  function stage(w = 1920, h = 1080) {
    W = w; H = h;
    cv = document.getElementById("c") || document.body.appendChild(Object.assign(document.createElement("canvas"), { id: "c" }));
    cv.width = Math.round(W * SCALE); cv.height = Math.round(H * SCALE);
    ctx = cv.getContext("2d");
    return ctx;
  }
  /** A canvas of the stage's size, to draw a shot on before placing it. */
  const layer = () => Object.assign(document.createElement("canvas"), { width: cv.width, height: cv.height });
  const reset = c => { c.setTransform(1, 0, 0, 1, 0, 0); c.clearRect(0, 0, c.canvas.width, c.canvas.height); c.setTransform(SCALE, 0, 0, SCALE, 0, 0); return c; };

  // ---- camera: something always moves ----
  /** A slow push and drift about the centre: zoom grows by `push` a second, x by `drift` px. */
  function camera(c, t, { push = 0.03, drift = 0, x = W / 2, y = H / 2 } = {}) {
    const z = 1 + push * t;
    c.translate(x + drift * t, y); c.scale(z, z); c.translate(-x, -y);
    return z;
  }

  // ---- text ----
  /** Words that fade up from blurred to sharp with a small rise, one after another, and
   *  leave the same way from `out` on. Sentence case, the brand font, no bounce. A line wider
   *  than `width` wraps; the rows sit centred on y. `times`: each word's own start (the voice). */
  function words(c, text, t, at, { x = W / 2, y = H / 2, size = 72, font = "600 {s}px Head, system-ui, sans-serif", color = "#fff",
    gap = 0.075, dur = 0.42, rise = 0.32, out = Infinity, align = "center", track = -0.03, times = null, width = W * 0.8, leading = 1.3 } = {}) {
    c.save();
    c.font = font.replace("{s}", size); c.letterSpacing = size * track + "px"; c.textBaseline = "alphabetic";
    const list = String(text).split(/\s+/).filter(Boolean), space = c.measureText(" ").width;
    const widths = list.map(w => c.measureText(w).width);
    const rows = [[]]; let used = 0;   // words into rows no wider than `width`
    list.forEach((_, i) => {
      if (rows.at(-1).length && used + space + widths[i] > width) { rows.push([]); used = 0; }
      used += (rows.at(-1).length ? space : 0) + widths[i]; rows.at(-1).push(i);
    });
    const spot = [];
    rows.forEach((row, r) => {
      const all = row.reduce((s, i) => s + widths[i], 0) + space * (row.length - 1);
      let left = align === "center" ? x - all / 2 : align === "right" ? x - all : x;
      const top = y + (r - (rows.length - 1) / 2) * size * leading;
      for (const i of row) { spot[i] = [left, top]; left += widths[i] + space; }
    });
    list.forEach((w, i) => {
      const [left, top] = spot[i];
      const start = times ? times[i] : at + i * gap;
      const leave = Number.isFinite(out) ? ease.inCubic(prog(t, out + i * gap * 0.6, out + i * gap * 0.6 + dur * 0.7)) : 0;
      const k = ease.outCubic(prog(t, start, start + dur)) * (1 - leave);
      if (k > 0.001) {
        c.globalAlpha = k; c.filter = k < 0.999 ? `blur(${((1 - k) * size * 0.14 * SCALE).toFixed(2)}px)` : "none";
        c.fillStyle = color; c.fillText(w, left, top + (1 - k) * size * rise);
      }
    });
    c.restore();
  }
  /** Solid ink on the top half of the letters fading to `to` at the bottom: polish, on dark grounds. */
  function inkFade(c, y, size, from = "#fff", to = "#9a9aa2") {
    const g = c.createLinearGradient(0, y - size * 0.75, 0, y + size * 0.1);
    g.addColorStop(0, from); g.addColorStop(0.5, from); g.addColorStop(1, to);
    return g;
  }

  // ---- transitions: every shot becomes the next ----
  /** The shape `from` (a circle {x, y, r} or a box {x, y, w, h, r}) grows to fill the frame,
   *  flooded with the next shot's ground first, then the next shot eases in from 93 %.
   *  k is the transition's progress 0..1; drawNext(c) draws the next shot on c. */
  function morph(c, k, from, ground, drawNext, { squash = 0.08 } = {}) {
    if (k <= 0) return;
    // An anticipation: the shape squeezes a little just before it grows.
    const e = ease.inOutCubic(k), pre = k < 0.15 ? 1 - squash * Math.sin((k / 0.15) * Math.PI) : 1;
    c.save(); c.beginPath();
    if (from.r !== undefined && from.w === undefined) {
      const big = Math.hypot(W, H) * 0.6;
      c.arc(lerp(from.x, W / 2, e), lerp(from.y, H / 2, e), lerp(from.r * pre, big, e), 0, TAU);
    } else {
      c.roundRect(lerp(from.x, -20, e), lerp(from.y, -20, e), lerp(from.w * pre, W + 40, e), lerp(from.h * pre, H + 40, e), lerp(from.r || 0, 0, e));
    }
    c.clip(); c.fillStyle = ground; c.fillRect(0, 0, W, H);
    const n = prog(e, 0.12, 1);
    if (n > 0) {
      const z = lerp(0.93, 1, ease.outCubic(n));
      c.globalAlpha = ease.outCubic(n); c.translate(W / 2, H / 2); c.scale(z, z); c.translate(-W / 2, -H / 2);
      drawNext(c);
    }
    c.restore();
  }

  // ---- feel ----
  let POSE = 0, BOIL = 0;
  /** A seeded 1 to 2 px jitter a pose: line boil, the hand-drawn look. Call once a layer. */
  const boil = (amt = 1.4) => { const i = BOIL++; return [(rand(POSE, i) - 0.5) * 2 * amt, (rand(POSE, i + 57) - 0.5) * 2 * amt]; };
  /** A flat hard shadow under what is drawn next (offsets scale with the render). */
  const sticker = (c, on = true, ink = "rgba(17,17,17,.26)") => {
    c.shadowColor = on ? ink : "transparent"; c.shadowOffsetX = 16 * SCALE; c.shadowOffsetY = 18 * SCALE; c.shadowBlur = 0;
  };
  /** Film grain, seeded by t. */
  let grainTile;
  function grain(c, t, amount = 0.06) {
    if (!grainTile) {
      grainTile = Object.assign(document.createElement("canvas"), { width: 256, height: 256 });
      const g = grainTile.getContext("2d"), d = g.createImageData(256, 256);
      for (let i = 0; i < d.data.length; i += 4) { const v = rand(i, 3) * 255; d.data[i] = d.data[i + 1] = d.data[i + 2] = v; d.data[i + 3] = 255; }
      g.putImageData(d, 0, 0);
    }
    c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = amount; c.globalCompositeOperation = "overlay";
    const f = Math.floor(t * 24), ox = rand(f, 1) * 256, oy = rand(f, 2) * 256;
    c.fillStyle = c.createPattern(grainTile, "repeat"); c.translate(-ox, -oy); c.fillRect(ox, oy, c.canvas.width, c.canvas.height);
    c.restore();
  }
  function vignette(c, amount = 0.45) {
    c.save(); c.setTransform(1, 0, 0, 1, 0, 0);
    const w = c.canvas.width, h = c.canvas.height, g = c.createRadialGradient(w / 2, h / 2, h * 0.35, w / 2, h / 2, Math.hypot(w, h) * 0.6);
    g.addColorStop(0, "rgba(0,0,0,0)"); g.addColorStop(1, `rgba(0,0,0,${amount})`);
    c.fillStyle = g; c.fillRect(0, 0, w, h); c.restore();
  }
  /** Old screen lines and a soft roll. */
  function scanlines(c, t, amount = 0.18) {
    c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.fillStyle = `rgba(0,0,0,${amount})`;
    const step = 3 * SCALE, roll = (t * 40 * SCALE) % step;
    for (let y = roll; y < c.canvas.height; y += step) c.fillRect(0, y, c.canvas.width, SCALE);
    c.restore();
  }
  /** A light band across what was drawn in the box (a wordmark landing). k: 0..1 across. */
  function sweep(c, k, box, width = 0.18) {
    if (k <= 0 || k >= 1) return;
    c.save(); c.globalCompositeOperation = "source-atop";
    const x = lerp(box.x - box.w * width, box.x + box.w * (1 + width), k), g = c.createLinearGradient(x - box.w * width, 0, x + box.w * width, 0);
    g.addColorStop(0, "rgba(255,255,255,0)"); g.addColorStop(0.5, "rgba(255,255,255,.55)"); g.addColorStop(1, "rgba(255,255,255,0)");
    c.fillStyle = g; c.fillRect(box.x, box.y, box.w, box.h); c.restore();
  }
  /** Ink pop: short radial ticks that shoot out and fade, on a payoff beat. */
  function pop(c, t, at, { x = W / 2, y = H / 2, r = 120, n = 8, color = "#111", width = 6 } = {}) {
    const k = prog(t, at, at + 0.35); if (k <= 0 || k >= 1) return;
    c.save(); c.strokeStyle = color; c.lineWidth = width; c.lineCap = "round"; c.globalAlpha = 1 - k;
    for (let i = 0; i < n; i++) {
      const a = (i / n) * TAU + 0.3, r0 = r * (1 + ease.outCubic(k) * 0.5), r1 = r0 + r * 0.35 * (1 - k);
      c.beginPath(); c.moveTo(x + Math.cos(a) * r0, y + Math.sin(a) * r0); c.lineTo(x + Math.cos(a) * r1, y + Math.sin(a) * r1); c.stroke();
    }
    c.restore();
  }
  /** Pictures, loaded before the first frame. */
  const pictures = {};
  // Asked for with CORS: the editor's preview frame is sandboxed, and a puppet reads pixels.
  const picture = (name, src) => (pictures[name] = Object.assign(new Image(), { crossOrigin: "anonymous", src }));
  /** Places a picture by its visible middle (not its file's), `w` wide. */
  function place(c, img, x, y, w, alpha = 1) {
    if (!img?.complete || !img.naturalWidth) return;
    const h = (w * img.naturalHeight) / img.naturalWidth;
    c.save(); c.globalAlpha = alpha; c.drawImage(img, x - w / 2, y - h / 2, w, h); c.restore();
  }

  // ---- pictures bent and pinned ----
  /** Draws the triangle s (three [x, y] of the picture) onto the triangle d of the stage. */
  function tri(c, img, s, d) {
    const [[x0, y0], [x1, y1], [x2, y2]] = s, [[u0, v0], [u1, v1], [u2, v2]] = d;
    // Grown by half a pixel about its middle, so neighbours leave no seam.
    const mx = (u0 + u1 + u2) / 3, my = (v0 + v1 + v2) / 3, g = p => { const dx = p[0] - mx, dy = p[1] - my, l = Math.hypot(dx, dy) || 1; return [p[0] + (dx / l) * 0.6, p[1] + (dy / l) * 0.6]; };
    const [a, b, e] = [g([u0, v0]), g([u1, v1]), g([u2, v2])];
    const den = x0 * (y1 - y2) + x1 * (y2 - y0) + x2 * (y0 - y1); if (!den) return;
    const m11 = (u0 * (y1 - y2) + u1 * (y2 - y0) + u2 * (y0 - y1)) / den, m12 = (u0 * (x2 - x1) + u1 * (x0 - x2) + u2 * (x1 - x0)) / den;
    const m21 = (v0 * (y1 - y2) + v1 * (y2 - y0) + v2 * (y0 - y1)) / den, m22 = (v0 * (x2 - x1) + v1 * (x0 - x2) + v2 * (x1 - x0)) / den;
    const dx = (u0 * (x1 * y2 - x2 * y1) + u1 * (x2 * y0 - x0 * y2) + u2 * (x0 * y1 - x1 * y0)) / den;
    const dy = (v0 * (x1 * y2 - x2 * y1) + v1 * (x2 * y0 - x0 * y2) + v2 * (x0 * y1 - x1 * y0)) / den;
    c.save(); c.beginPath(); c.moveTo(...a); c.lineTo(...b); c.lineTo(...e); c.closePath(); c.clip();
    c.transform(m11, m21, m12, m22, dx, dy); c.drawImage(img, 0, 0); c.restore();
  }
  /** A picture pinned by its four corners (top left, top right, bottom right, bottom left, in
   *  stage pixels): a screen in a hand, a poster on a tracked wall. Perspective-correct. */
  function pin(c, img, corners, n = 12) {
    if (!img?.naturalWidth && !img?.width) return;
    const iw = img.naturalWidth || img.width, ih = img.naturalHeight || img.height;
    const hm = homography(corners), at = (u, v) => { const w = hm[6] * u + hm[7] * v + 1; return [(hm[0] * u + hm[1] * v + hm[2]) / w, (hm[3] * u + hm[4] * v + hm[5]) / w]; };
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const [u0, u1, v0, v1] = [i / n, (i + 1) / n, j / n, (j + 1) / n], S = (u, v) => [u * iw, v * ih];
      tri(c, img, [S(u0, v0), S(u1, v0), S(u1, v1)], [at(u0, v0), at(u1, v0), at(u1, v1)]);
      tri(c, img, [S(u0, v0), S(u1, v1), S(u0, v1)], [at(u0, v0), at(u1, v1), at(u0, v1)]);
    }
  }
  /** The map from the unit square to four corners. */
  function homography(q) {
    const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = q;
    const dx1 = x1 - x2, dx2 = x3 - x2, dx3 = x0 - x1 + x2 - x3, dy1 = y1 - y2, dy2 = y3 - y2, dy3 = y0 - y1 + y2 - y3;
    const den = dx1 * dy2 - dx2 * dy1, g = (dx3 * dy2 - dx2 * dy3) / den, h = (dx1 * dy3 - dx3 * dy1) / den;
    return [x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h];
  }
  /** A puppet: a picture (a cut-out person) bent by pins, as a mesh. pins: [{x, y}] in the
   *  picture's pixels. draw(c, moves, x, y, w): moves[i] = {dx, dy, rot, s, ox, oy} moves pin
   *  i rigidly (rot in radians about ox, oy, default the pin); every point follows the pins
   *  near it. Put two still pins on the feet so the figure stays planted. People only:
   *  objects move better as plain layers. */
  function puppet(img, pins, { cols = 28 } = {}) {
    let tris = null, own = null;
    const build = () => {
      const iw = img.naturalWidth, ih = img.naturalHeight, rows = Math.max(2, Math.round((cols * ih) / iw));
      const probe = Object.assign(document.createElement("canvas"), { width: iw, height: ih }).getContext("2d", { willReadFrequently: true });
      probe.drawImage(img, 0, 0); const alpha = probe.getImageData(0, 0, iw, ih).data;
      const solid = (x, y) => alpha[(Math.min(ih - 1, Math.max(0, Math.round(y))) * iw + Math.min(iw - 1, Math.max(0, Math.round(x)))) * 4 + 3] > 8;
      const P = (i, j) => [(i / cols) * iw, (j / rows) * ih];
      tris = [];
      for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
        // A cell with nothing in it is left out (its corners and middle all clear).
        const [a, b, e, f] = [P(i, j), P(i + 1, j), P(i + 1, j + 1), P(i, j + 1)];
        if (![a, b, e, f, [(a[0] + e[0]) / 2, (a[1] + e[1]) / 2]].some(p => solid(...p))) continue;
        tris.push([a, b, e], [a, e, f]);
      }
    };
    const bend = (p, moves) => {
      let wx = 0, wy = 0, wt = 0;
      pins.forEach((q, i) => {
        const m = moves[i] || {}, w = 1 / ((p[0] - q.x) ** 2 + (p[1] - q.y) ** 2 + 400) ** 2;
        const ox = m.ox ?? q.x, oy = m.oy ?? q.y, s = m.s ?? 1, r = m.rot || 0, x = (p[0] - ox) * s, y = (p[1] - oy) * s;
        wx += w * (ox + x * Math.cos(r) - y * Math.sin(r) + (m.dx || 0)); wy += w * (oy + x * Math.sin(r) + y * Math.cos(r) + (m.dy || 0)); wt += w;
      });
      return [wx / wt, wy / wt];
    };
    return {
      draw(c, moves, x, y, w) {
        if (!img.naturalWidth) return;
        if (!tris) build();
        // Onto a layer of its own first, so a shadow or fade falls on the whole figure once
        // (per triangle, the overlaps would show as lines).
        own ??= layer(); const g = own.getContext("2d");
        g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, own.width, own.height); g.setTransform(c.getTransform());
        const k = w / img.naturalWidth;
        for (const t of tris) tri(g, img, t, t.map(p => { const [bx, by] = bend(p, moves); return [x + bx * k, y + by * k]; }));
        c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.drawImage(own, 0, 0); c.restore();
      },
    };
  }
  /** A tracked point (from `aftercast motion track`, its .track.js) at second t:
   *  {x, y, rot, scale, corners}, in the clip's pixels; null where it was lost. */
  function follow(name, t) {
    const d = window.TRACKS?.[name]; if (!d) return null;
    const f = t * d.fps, i = Math.floor(f), a = d.frames[i], b = d.frames[i + 1] || a;
    if (!a || a.lost) return null;
    const k = f - i, L = (p, q) => p + (q - p) * k;
    return { x: L(a.x, b.x), y: L(a.y, b.y), rot: L(a.rot, b.rot), scale: L(a.scale, b.scale), corners: a.corners && b.corners && a.corners.map((p, j) => [L(p[0], b.corners[j][0]), L(p[1], b.corners[j][1])]) };
  }

  // ---- space: flat panels in 3D (WebGL 2; render with --gpu) ----
  /** A perspective stage of flat panels, each a canvas you draw with 2D code, so UI and type
   *  stay sharp. world units are about screen pixels with the eye ~1600 away at fov 36; y up.
   *  panel: {tex, w, h, pos: [x, y, z], rot: [rx, ry, rz], scale, alpha, bias, blur}
   *  view:  {eye, target, up, fov, focus, aperture, fog: {near, far, color: [r, g, b]}}
   *  draw(c, panels, view) paints them onto the 2D frame; project(p, view) gives the stage
   *  pixel of a world point (for glows, cursors, 2D extras that follow a panel). */
  function space() {
    const gc = Object.assign(document.createElement("canvas"), { width: cv.width, height: cv.height });
    const gl = gc.getContext("webgl2", { premultipliedAlpha: true, antialias: true, preserveDrawingBuffer: true });
    if (!gl) { console.error("no WebGL 2: render with --gpu"); return null; }
    const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const prog = gl.createProgram();
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, `#version 300 es
      in vec2 p; uniform mat4 mvp; uniform mat4 mv; uniform vec2 size; out vec2 uv; out float depth;
      void main() { uv = p + 0.5; vec4 v = vec4(p * size, 0.0, 1.0); depth = -(mv * v).z; gl_Position = mvp * v; }`));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, `#version 300 es
      precision highp float; in vec2 uv; in float depth; uniform sampler2D tex; uniform float alpha, blur, focus, aperture, fogNear, fogFar; uniform vec3 fog;
      out vec4 o; void main() {
        float b = blur + aperture * abs(depth - focus) / max(focus, 1.0) * 6.0;
        vec4 c = texture(tex, uv, b);
        float f = fogFar > fogNear ? clamp((depth - fogNear) / (fogFar - fogNear), 0.0, 1.0) : 0.0;
        c.rgb = mix(c.rgb, fog * c.a, f); o = c * alpha; }`));
    gl.linkProgram(prog); gl.useProgram(prog);
    const buf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(prog, "p"); gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    const U = n => gl.getUniformLocation(prog, n);
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    const aniso = gl.getExtension("EXT_texture_filter_anisotropic");
    // Matrices, column major.
    const mul = (a, b) => { const r = new Array(16).fill(0); for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) for (let k = 0; k < 4; k++) r[j * 4 + i] += a[k * 4 + i] * b[j * 4 + k]; return r; };
    const sub = (a, b) => a.map((v, i) => v - b[i]), cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    const norm = a => { const l = Math.hypot(...a) || 1; return a.map(v => v / l); }, dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const lookAt = (eye, target, up) => { const z = norm(sub(eye, target)), x = norm(cross(up, z)), y = cross(z, x);
      return [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1]; };
    const persp = (fov, aspect, n, f) => { const t = 1 / Math.tan((fov * Math.PI) / 360); return [t / aspect, 0, 0, 0, 0, t, 0, 0, 0, 0, (f + n) / (n - f), -1, 0, 0, (2 * f * n) / (n - f), 0]; };
    const model = ({ pos = [0, 0, 0], rot = [0, 0, 0], scale = 1 }) => {
      const [cx, sx, cy, sy, cz, sz] = [Math.cos(rot[0]), Math.sin(rot[0]), Math.cos(rot[1]), Math.sin(rot[1]), Math.cos(rot[2]), Math.sin(rot[2])];
      const Rx = [1, 0, 0, 0, 0, cx, sx, 0, 0, -sx, cx, 0, 0, 0, 0, 1], Ry = [cy, 0, -sy, 0, 0, 1, 0, 0, sy, 0, cy, 0, 0, 0, 0, 1], Rz = [cz, sz, 0, 0, -sz, cz, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
      const T = [scale, 0, 0, 0, 0, scale, 0, 0, 0, 0, scale, 0, pos[0], pos[1], pos[2], 1];
      return mul(T, mul(Ry, mul(Rx, Rz)));
    };
    const cam = v => { const view = lookAt(v.eye, v.target || [0, 0, 0], v.up || [0, 1, 0]); return { view, proj: persp(v.fov || 36, W / H, 10, 40000) }; };
    return {
      /** A texture of a canvas; call update() after drawing on the canvas again. */
      texture(canvas) {
        const tex = gl.createTexture();
        const update = () => {
          gl.bindTexture(gl.TEXTURE_2D, tex); gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvas); gl.generateMipmap(gl.TEXTURE_2D);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          if (aniso) gl.texParameterf(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, 8);
        };
        update(); return { tex, update, canvas };
      },
      draw(c, panels, v) {
        const { view, proj } = cam(v), vp = mul(proj, view);
        gl.viewport(0, 0, gc.width, gc.height); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
        const fog = v.fog || {};
        gl.uniform1f(U("focus"), v.focus || 1600); gl.uniform1f(U("aperture"), v.aperture || 0);
        gl.uniform1f(U("fogNear"), fog.near || 0); gl.uniform1f(U("fogFar"), fog.far || 0); gl.uniform3fv(U("fog"), fog.color || [0, 0, 0]);
        // Back to front by depth along the view; `bias` lifts a panel over one at its depth.
        const list = panels.filter(p => (p.alpha ?? 1) > 0.001).map(p => { const m = model(p), mv = mul(view, m); return { p, m, mv, d: -mv[14] - (p.bias || 0) }; })
          .filter(x => x.d > 0).sort((a, b) => b.d - a.d);
        for (const { p, m, mv } of list) {
          gl.uniformMatrix4fv(U("mvp"), false, mul(vp, m)); gl.uniformMatrix4fv(U("mv"), false, mv);
          gl.uniform2f(U("size"), p.w, p.h); gl.uniform1f(U("alpha"), p.alpha ?? 1); gl.uniform1f(U("blur"), p.blur || 0);
          gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, p.tex.tex); gl.uniform1i(U("tex"), 0);
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }
        c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.drawImage(gc, 0, 0); c.restore();
      },
      project(pt, v) {
        const { view, proj } = cam(v), m = mul(proj, view), x = pt[0], y = pt[1], z = pt[2];
        const cx = m[0] * x + m[4] * y + m[8] * z + m[12], cy = m[1] * x + m[5] * y + m[9] * z + m[13], cw = m[3] * x + m[7] * y + m[11] * z + m[15];
        return [(cx / cw * 0.5 + 0.5) * W, (1 - (cy / cw * 0.5 + 0.5)) * H];
      },
    };
  }
  /** A canvas for a panel's face, `scale` times its size so type stays sharp up close. */
  function face(w, h, draw, scale = 2) {
    const c = Object.assign(document.createElement("canvas"), { width: Math.round(w * scale), height: Math.round(h * scale) });
    const g = c.getContext("2d"); g.scale(scale, scale); draw(g, w, h); return c;
  }

  // ---- the voice (voice.js, written by `aftercast motion new --project`) ----
  /** The line being said at t, and how far into it: { line, i, k } or null. */
  function said(t) {
    const v = window.VOICE; if (!v) return null;
    const i = v.lines.findIndex(l => t >= l.s && t < l.e + 0.35);
    return i < 0 ? null : { line: v.lines[i], i, k: prog(t, v.lines[i].s, v.lines[i].e) };
  }
  /** The start of each word of a line, for words({ times }): text lands as it is spoken. */
  const wordTimes = line => line.words.map(w => w.s - 0.05);

  // ---- the contract ----
  /** draw(c, t) draws second t. beats: { name: seconds } (or a function of the voice) become
   *  window.EVENTS for the sound mixer, so a re-timed page re-times its sound. */
  /** blur: motion blur sub-frames over half a frame (12 hides the steps of fast moves; it
   *  only applies to rendered video, so stills and sheets stay quick). */
  function run({ total, size = [1920, 1080], draw, beats = {}, fonts = [], posterise = 0, blur = 0 }) {
    stage(size[0], size[1]);
    window.SIZE = size; window.TOTAL = total;
    window.EVENTS = Object.entries(beats).flatMap(([name, at]) => (Array.isArray(at) ? at.map((t, i) => ({ name: `${name}.${i}`, t })) : [{ name, t: at }]));
    if (!window.EVENTS.some(e => e.name === "end")) window.EVENTS.push({ name: "end", t: total });
    const one = t => {
      const tp = pose(t, posterise); POSE = Math.round(tp * (posterise || 60)); BOIL = 0;
      reset(ctx); ctx.save(); draw(ctx, tp); ctx.restore();
    };
    const fps = parseFloat(q.get("fps") || "0");
    let acc;
    const render = t => {
      if (!(blur > 1 && fps) || posterise) return one(t);
      acc ??= layer(); const a = acc.getContext("2d");
      for (let i = 0; i < blur; i++) {   // a running mean of the sub-frames
        one(t + ((i + 0.5) / blur - 0.5) * (0.5 / fps));
        a.setTransform(1, 0, 0, 1, 0, 0); a.globalAlpha = 1 / (i + 1); if (!i) a.clearRect(0, 0, acc.width, acc.height); a.drawImage(cv, 0, 0);
      }
      ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.clearRect(0, 0, cv.width, cv.height); ctx.drawImage(acc, 0, 0);
    };
    window.renderAt = render;
    const imgs = () => Promise.all(Object.values(pictures).map(i => i.decode().catch(() => console.error("no picture " + i.src))));
    window.ready = Promise.all([...fonts.map(f => document.fonts.load(f).catch(() => console.error("no font " + f))), imgs()]).then(() => {
      if (q.has("t")) render(parseFloat(q.get("t")));
      else { // Opened in a browser: it plays, looping, with the voice if there is one.
        const audio = window.VOICE?.src && Object.assign(new Audio(window.VOICE.src), { loop: true });
        let t0 = performance.now(); document.addEventListener("click", () => { audio?.play(); t0 = performance.now(); if (audio) audio.currentTime = 0; });
        (function tick() { render(((performance.now() - t0) / 1000) % total); requestAnimationFrame(tick); })();
      }
      return true;
    });
  }

  return { SCALE, TAU, get W() { return W; }, get H() { return H; }, clamp, lerp, prog, ease, rand, pose, stage, layer, reset, camera,
    words, inkFade, morph, boil, sticker, grain, vignette, scanlines, sweep, pop, picture, pictures, place, said, wordTimes, run,
    tri, pin, homography, puppet, follow, space, face };
})();
