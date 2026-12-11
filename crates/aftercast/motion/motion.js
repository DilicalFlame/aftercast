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
  const picture = (name, src) => (pictures[name] = Object.assign(new Image(), { src }));
  /** Places a picture by its visible middle (not its file's), `w` wide. */
  function place(c, img, x, y, w, alpha = 1) {
    if (!img?.complete || !img.naturalWidth) return;
    const h = (w * img.naturalHeight) / img.naturalWidth;
    c.save(); c.globalAlpha = alpha; c.drawImage(img, x - w / 2, y - h / 2, w, h); c.restore();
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
  function run({ total, size = [1920, 1080], draw, beats = {}, fonts = [], posterise = 0 }) {
    stage(size[0], size[1]);
    window.SIZE = size; window.TOTAL = total;
    window.EVENTS = Object.entries(beats).flatMap(([name, at]) => (Array.isArray(at) ? at.map((t, i) => ({ name: `${name}.${i}`, t })) : [{ name, t: at }]));
    if (!window.EVENTS.some(e => e.name === "end")) window.EVENTS.push({ name: "end", t: total });
    const render = t => {
      const tp = pose(t, posterise); POSE = Math.round(tp * (posterise || 60)); BOIL = 0;
      reset(ctx); ctx.save(); draw(ctx, tp); ctx.restore();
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
    words, inkFade, morph, boil, sticker, grain, vignette, scanlines, sweep, pop, picture, pictures, place, said, wordTimes, run };
})();
