// What the canvas puts on a video: text, shapes and overlays, drawn by the page into a
// picture the render lays on as it is, so the export looks as the canvas does. `style` on
// the clip says how it was drawn, to draw it again.
import { app, ui, api, audio, ax, un, toEdit, saveSeq, saveDrawn, fail, toast, start, load, seekTo } from "./core.svelte.js";
import { tlx, copy, scenesTrack, change, clipById, picked } from "./seq.svelte.js";

export const fonts = $state({ files: [], families: [], want: 0, burnable: [], fetched: 0 });
const title = id => id.split("-").map(w => w[0].toUpperCase() + w.slice(1)).join(" ");
const added = new Set();
// The families there are: each file a face of its family, fetched when it is first drawn.
export async function loadFonts() {
  const got = await api("api/fonts");
  const inner = new Map(got.faces ?? []), families = new Set();
  // Fetched ones are named by their file; any other font put in the folder by what it says.
  const ours = /^(.+)-(\d+)-(latin|devanagari)\.(woff2|ttf)$/;
  for (const f of got.files) {
    const m = f.match(ours);
    if (m?.[4] === "woff2" && got.files.includes(f.replace(/woff2$/, "ttf"))) continue; // the same face
    const family = m ? title(m[1]) : inner.get(f) ?? f.replace(/\.\w+$/, "");
    families.add(family);
    if (added.has(f)) continue;
    added.add(f);
    document.fonts.add(new FontFace(family, `url("font/${encodeURIComponent(f)}")`, m ? { weight: m[2], ...(m[3] === "devanagari" ? { unicodeRange: "U+0900-097F, U+1CD0-1CFF, U+200C-200D, U+25CC, U+A8E0-A8FF" } : {}) } : {}));
  }
  fonts.files = got.files; fonts.want = got.families;
  fonts.families = [...families].sort();
  fonts.burnable = [...new Set(inner.values())].sort(); // what ffmpeg can write with
  // Whether everything offered has been fetched in the form ffmpeg reads.
  fonts.fetched = new Set(got.files.map(f => f.match(ours)).filter(m => m?.[4] === "ttf").map(m => m[1])).size;
}
export const installFonts = () => start("api/fonts/install", {});

const frame = () => app.Q?.seq.size ?? [1920, 1080];
const WIDE = 1920; // the sizes below are of a frame this wide
const tall = () => (WIDE * frame()[1]) / frame()[0];

/* ---- drawing ---- */
// A text's picture: { canvas, w, h } with w and h in pixels of the frame.
async function drawText(text, s) {
  const k = 2, px = s.size * k, face = `${s.weight} ${px}px "${s.font}", "Noto Sans Devanagari", sans-serif`;
  await document.fonts.load(face, text).catch(() => {});
  const lines = text.split("\n"), c = document.createElement("canvas"), g = c.getContext("2d");
  g.font = face;
  const pad = px * (s.back ? 0.45 : 0.3), step = px * 1.35;
  const wide = Math.max(1, ...lines.map(l => g.measureText(l).width));
  c.width = Math.ceil(wide + pad * 2); c.height = Math.ceil(step * lines.length + pad * 2);
  if (s.back) { g.fillStyle = s.back; g.beginPath(); g.roundRect(0, 0, c.width, c.height, px * 0.25); g.fill(); }
  g.font = face; g.textBaseline = "middle"; g.textAlign = s.align ?? "center";
  const x = { left: pad, center: c.width / 2, right: c.width - pad }[s.align ?? "center"];
  lines.forEach((l, i) => {
    const y = pad + step * (i + 0.5);
    if (s.shadow) { g.shadowColor = "rgba(0,0,0,.55)"; g.shadowOffsetX = g.shadowOffsetY = px * 0.04; g.shadowBlur = px * 0.08; }
    if (s.outline) { g.lineJoin = "round"; g.lineWidth = px * 0.12; g.strokeStyle = s.outline; g.strokeText(l, x, y); g.shadowColor = "transparent"; }
    g.fillStyle = s.color; g.fillText(l, x, y); g.shadowColor = "transparent";
  });
  return { canvas: c, w: c.width / k, h: c.height / k };
}
export const SHAPES = { rect: [640, 400], round: [640, 400], square: [500, 500], circle: [500, 500], ring: [500, 500], triangle: [560, 480], star: [520, 520], line: [800, 16], arrow: [640, 200], frame: [1920, 1080] };
export const OVERLAYS = { vignette: "Vignette", "shade-bottom": "Shade below", "shade-top": "Shade above", letterbox: "Cinema bars", tint: "Colour wash", grain: "Film grain", border: "Border", leak: "Light leak" };
// A shape or an overlay drawn into a canvas of that size.
export function paint(c, s) {
  const g = c.getContext("2d"), w = c.width, h = c.height, u = w / 1920, name = s.shape ?? s.overlay;
  g.clearRect(0, 0, w, h); g.fillStyle = g.strokeStyle = s.color; g.beginPath();
  const fade = (grad, from, to) => { grad.addColorStop(0, from); grad.addColorStop(1, to); g.fillStyle = grad; g.fillRect(0, 0, w, h); };
  if (s.color2) { // across the whole shape, at its angle (0 left to right, 90 top to bottom)
    const a = ((s.angle ?? 0) * Math.PI) / 180, x = Math.cos(a), y = Math.sin(a), half = (Math.abs(x) * w + Math.abs(y) * h) / 2;
    const grad = g.createLinearGradient(w / 2 - x * half, h / 2 - y * half, w / 2 + x * half, h / 2 + y * half);
    grad.addColorStop(0, s.color); grad.addColorStop(1, s.color2); g.fillStyle = grad;
  }
  const filled = () => { // the path filled, its outline drawn inside its edge
    g.fill();
    if (!s.outline) return;
    g.save(); g.clip(); g.lineWidth = 2 * (s.outlineWidth ?? 8) * u; g.strokeStyle = s.outline; g.stroke(); g.restore();
  };
  if (name === "rect" || name === "square" || name === "line") { g.rect(0, 0, w, h); filled(); }
  else if (name === "round") { g.roundRect(0, 0, w, h, Math.min(w, h) * 0.16); filled(); }
  else if (name === "circle") { g.ellipse(w / 2, h / 2, w / 2, h / 2, 0, 0, 7); filled(); }
  else if (name === "ring") { g.strokeStyle = g.fillStyle; g.lineWidth = w * 0.07; g.ellipse(w / 2, h / 2, w * 0.46, h * 0.46, 0, 0, 7); g.stroke(); }
  else if (name === "triangle") { g.moveTo(w / 2, 0); g.lineTo(w, h); g.lineTo(0, h); g.closePath(); filled(); }
  else if (name === "star") { for (let i = 0; i < 10; i++) { const a = (i * Math.PI) / 5 - Math.PI / 2, r = i % 2 ? 0.2 : 0.5; g.lineTo(w / 2 + Math.cos(a) * r * w, h * 0.53 + Math.sin(a) * r * h); } g.closePath(); filled(); }
  else if (name === "arrow") { g.moveTo(0, h * 0.36); g.lineTo(w * 0.68, h * 0.36); g.lineTo(w * 0.68, 0); g.lineTo(w, h / 2); g.lineTo(w * 0.68, h); g.lineTo(w * 0.68, h * 0.64); g.lineTo(0, h * 0.64); g.closePath(); filled(); }
  else if (name === "frame" || name === "border") { g.strokeStyle = g.fillStyle; g.lineWidth = (name === "frame" ? 60 : 24) * u * 2; g.strokeRect(0, 0, w, h); }
  else if (name === "letterbox") { const bar = Math.max(0, (h - w / 2.39) / 2) || h * 0.12; g.fillRect(0, 0, w, bar); g.fillRect(0, h - bar, w, bar); }
  else if (name === "tint") { g.globalAlpha = 0.28; g.fillRect(0, 0, w, h); g.globalAlpha = 1; }
  else if (name === "vignette") fade(g.createRadialGradient(w / 2, h / 2, h * 0.35, w / 2, h / 2, w * 0.62), s.color + "00", s.color + "e6");
  else if (name === "shade-bottom") fade(g.createLinearGradient(0, h * 0.5, 0, h), s.color + "00", s.color + "d9");
  else if (name === "shade-top") fade(g.createLinearGradient(0, h * 0.5, 0, 0), s.color + "00", s.color + "d9");
  else if (name === "leak") fade(g.createRadialGradient(w * 0.92, h * 0.08, 0, w * 0.92, h * 0.08, w * 0.7), s.color + "b0", s.color + "00");
  else if (name === "grain") { // specks from a fixed seed, so the same settings are the same file
    let seed = 7; const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
    for (let i = 0; i < (w * h) / 90; i++) { g.fillStyle = rnd() < 0.5 ? "rgba(255,255,255,.14)" : "rgba(0,0,0,.18)"; g.fillRect(rnd() * w, rnd() * h, 2, 2); }
  }
}
function drawn(s) {
  const c = document.createElement("canvas");
  [c.width, c.height] = s.kind === "shape" ? SHAPES[s.shape] : [WIDE, Math.round(tall())];
  if (s.shape === "frame") c.height = Math.round(tall());
  paint(c, s);
  return { canvas: c, w: c.width, h: c.height };
}
const upload = (url, ext) => api("api/element", { data: url.slice(url.indexOf(",") + 1), ext });
async function picture(style, text) {
  const p = style.kind === "text" ? await drawText(text || " ", style) : drawn(style);
  const { file } = await upload(p.canvas.toDataURL("image/png"), "png");
  return { file, w: p.w / WIDE, h: p.h / tall() };
}

/* ---- stickers, templates and favourites ---- */
const at = (x, y, w, h, more) => ({ x, y, w, h, ...more });
export const STICKERS = {
  heart: { w: 500, h: 460, shapes: [{ type: "path", d: "M 250 440 C 20 280 0 190 0 130 C 0 50 60 0 130 0 C 190 0 230 40 250 80 C 270 40 310 0 370 0 C 440 0 500 50 500 130 C 500 190 480 280 250 440 Z", fill: "#ff4d6d" }] },
  bubble: { w: 640, h: 440, shapes: [{ type: "rect", ...at(0, 0, 640, 340), r: 70 }, { type: "path", d: "M 110 320 L 90 440 L 250 330 Z" }] },
  tick: { w: 400, h: 400, shapes: [{ type: "ellipse", ...at(0, 0, 400, 400), fill: "#22c55e" }, { type: "path", d: "M 90 205 L 170 285 L 315 130", stroke: 52 }] },
  cross: { w: 400, h: 400, shapes: [{ type: "ellipse", ...at(0, 0, 400, 400), fill: "#ef4444" }, { type: "line", from: [125, 125], to: [275, 275], width: 52 }, { type: "line", from: [275, 125], to: [125, 275], width: 52 }] },
  burst: { w: 500, h: 500, shapes: [{ type: "star", ...at(0, 0, 500, 500), points: 16, inner: 0.78, fill: "#ffd84d" }, { type: "ellipse", ...at(105, 105, 290, 290), fill: "#ff5c5c" }] },
  ribbon: { w: 800, h: 180, shapes: [{ type: "path", d: "M 0 0 H 800 L 730 90 L 800 180 H 0 L 70 90 Z", fill: "#8b5cf6" }] },
  underline: { w: 700, h: 90, shapes: [{ type: "path", d: "M 20 62 C 180 20 420 88 680 34", stroke: 22, fill: "#ffd84d" }] },
  question: { w: 420, h: 420, shapes: [{ type: "ellipse", ...at(0, 0, 420, 420), fill: "#38bdf8" }, { type: "path", d: "M 140 160 C 140 70 290 70 290 160 C 290 220 215 215 215 280", stroke: 46 }, { type: "ellipse", ...at(188, 318, 54, 54) }] },
};
export const addSticker = (name, where) => addDrawing(STICKERS[name], name, where);
// Ready arrangements: words and drawings put on together, as one group.
const words = (text, font, size, weight, point) => ({ text, font, size, weight, point });
export const TEMPLATES = {
  "Lower third": [
    { drawing: { w: 820, h: 190, shapes: [{ type: "rect", ...at(0, 0, 820, 190), r: 18, fill: "#000000b3" }, { type: "rect", ...at(0, 0, 16, 190), fill: "#ff5c5c" }] }, point: [0.25, 0.82] },
    words("Your name", "Montserrat", 62, 700, [0.25, 0.79]), words("What you do", "Inter", 36, 400, [0.25, 0.855]),
  ],
  "Title card": [
    { drawing: { w: 1920, h: 1080, shapes: [{ type: "rect", ...at(0, 0, 1920, 1080), gradient: ["#1e1b4b", "#831843"], angle: 30 }] }, point: [0.5, 0.5] },
    words("The title", "Playfair Display", 150, 700, [0.5, 0.45]), words("a line under it", "Inter", 48, 400, [0.5, 0.6]),
  ],
  "Quote": [
    { drawing: { w: 1300, h: 560, shapes: [{ type: "rect", ...at(0, 0, 1300, 560), r: 40, fill: "#000000a6" }] }, point: [0.5, 0.5] },
    words("“Say the line\nworth keeping”", "Playfair Display", 92, 700, [0.5, 0.48]), words("who said it", "Inter", 40, 400, [0.5, 0.68]),
  ],
  "End card": [
    { drawing: { w: 1920, h: 1080, shapes: [{ type: "rect", ...at(0, 0, 1920, 1080), fill: "#0b0b0f" }] }, point: [0.5, 0.5] },
    words("Thank you for listening", "Montserrat", 96, 700, [0.5, 0.4]), words("Subscribe for the next one", "Inter", 48, 400, [0.5, 0.56]),
  ],
};
export async function addTemplate(name) {
  try {
    const s = copy(), now = audio.currentTime, stamp = Date.now().toString(36), ids = [];
    const start = +now.toFixed(3), end = +un(Math.min(toEdit(app.P.duration), ax(now) + 5)).toFixed(3);
    // Each part on a track of its own over the last, so they lie as written.
    for (const [i, part] of TEMPLATES[name].entries()) {
      const clip = { id: `t${stamp}${i}`, track: top(s), start, end, group: "g" + stamp, anim_in: i ? "slide-up" : "fade", anim_out: "fade" };
      if (part.drawing) {
        const w = part.drawing.w / WIDE, h = part.drawing.h / tall();
        Object.assign(clip, { file: await drawnFile(part.drawing), label: name, style: { kind: "draw", w, drawing: part.drawing }, place: middle(part.point, w, h) });
      } else {
        const style = { kind: "text", font: part.font, weight: part.weight, size: part.size, color: "#ffffff", back: "", outline: "", shadow: true };
        const p = await picture(style, part.text);
        Object.assign(clip, { file: p.file, text: part.text, label: part.text.split("\n")[0], style: { ...style, w: p.w }, place: middle(part.point, p.w, p.h) });
      }
      s.clips.push(clip); ids.push(clip.id);
    }
    tlx.clip = ids.at(-1); tlx.sel = ids;
    await saveSeq(s, `Added ${name}`);
    arrived(now);
  } catch (e) { fail(e); }
}
// The playhead past the way in, so that what was just put on is seen.
const arrived = now => seekTo(un(Math.min(toEdit(app.P.duration), ax(now) + 0.6)));
export const favorites = $state({ list: [] });
export async function loadFavorites() { favorites.list = (await api("api/favorites")).favorites; }
export async function saveFavorite() {
  const ids = picked(); if (!ids.length) return;
  const name = prompt("Name it (folder/name keeps it in a folder)", clipById(ids.at(-1))?.label || "");
  if (!name?.trim()) return;
  try { await api("api/favorite", { do: "save", name, ids }); await loadFavorites(); toast("Kept: it is in the Library, on every project."); } catch (e) { fail(e); }
}
export async function addFavorite(name) {
  try {
    const now = audio.currentTime, got = await api("api/favorite", { do: "add", name, at: toEdit(now) });
    await load(); tlx.sel = got.ids; tlx.clip = got.ids.at(-1) ?? null; arrived(now);
  } catch (e) { fail(e); }
}
export async function removeFavorite(name) {
  if (!confirm(`Forget the favourite "${name}"?`)) return;
  try { await api("api/favorite", { do: "remove", name }); await loadFavorites(); } catch (e) { fail(e); }
}

/* ---- on the timeline ---- */
// The track a new element goes on: a video track over the scenes, made when there is none.
function top(s, wanted) {
  const t = s.tracks.find(x => x.id === wanted && x.kind === "video") ?? s.tracks.find(x => x.kind === "video" && x.id !== scenesTrack() && !x.lock);
  if (t) return t.id;
  const id = "v" + (s.tracks.filter(x => x.kind === "video").length + 1);
  s.tracks.unshift({ id, kind: "video", name: "Elements" });
  return id;
}
// `at`: a second of the recording; `point`: its middle, in fractions of the frame.
function put(clip, { at = audio.currentTime, track } = {}) {
  const s = copy(), id = "e" + Date.now().toString(36);
  s.clips.push({ id, track: top(s, track), start: +at.toFixed(3), end: +un(Math.min(toEdit(app.P.duration), ax(at) + 5)).toFixed(3), ...clip });
  tlx.clip = id; tlx.sel = [id];
  return saveSeq(s, `Added ${(clip.label || "something").split("\n")[0].slice(0, 24)}`);
}
const middle = ([x, y], w, h) => [x - w / 2, y - h / 2, w, h].map(v => +v.toFixed(4));

export async function add(item, where = {}) {
  try {
    const point = where.point ?? (item.kind === "text" ? [0.5, item.y ?? 0.5] : [0.5, 0.5]);
    if (item.kind === "text") {
      const style = { kind: "text", font: item.font, weight: item.weight ?? 700, size: item.size, color: "#ffffff", back: "", outline: "", shadow: true };
      const text = item.text ?? "Your text", p = await picture(style, text);
      return put({ file: p.file, text, style: { ...style, w: p.w }, label: text, place: middle(point, p.w, p.h) }, where);
    }
    if (item.kind === "shape") {
      const style = { kind: "shape", shape: item.shape, color: item.color ?? "#ffffff" };
      const p = await picture(style), w = item.shape === "frame" ? 1 : p.w * 0.6, h = item.shape === "frame" ? 1 : p.h * 0.6;
      return put({ file: p.file, style: { ...style, w }, label: item.shape, place: middle(point, w, h) }, where);
    }
    const style = { kind: "overlay", overlay: item.overlay, color: item.color ?? (item.overlay === "leak" ? "#ff9a3c" : item.overlay === "tint" ? "#ff8c42" : item.overlay === "border" ? "#ffffff" : "#000000") };
    const p = await picture(style);
    return put({ file: p.file, style, label: OVERLAYS[item.overlay], place: [0, 0, 1, 1] }, where);
  } catch (e) { fail(e); }
}
// A picture from this computer.
export async function addFile(file, where = {}) {
  try {
    const url = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = no; r.readAsDataURL(file); });
    const img = new Image(); img.src = url; await img.decode();
    const ext = (file.name.split(".").pop() || "png").toLowerCase();
    const got = await upload(url, ext);
    const w = 0.4, h = (w * frame()[0] * img.height) / img.width / frame()[1];
    put({ file: got.file, label: file.name.slice(0, 80), place: middle(where.point ?? [0.5, 0.5], w, h) }, where);
  } catch (e) { fail(e); }
}
// Draws a clip's picture again, as `patch` changes it: it keeps its middle and how far it
// was sized from how it was drawn.
export async function restyle(id, patch, text, how) {
  try {
    const c = clipById(id); if (!c) return;
    const style = { kind: "text", font: fonts.families.includes("Inter") ? "Inter" : "sans-serif", weight: 700, size: 96, color: "#ffffff", back: "", outline: "", shadow: true, ...c.style, ...patch };
    const words = text ?? c.text, p = await picture(style, words);
    change(id, x => {
      x.file = p.file;
      if (style.kind === "text") {
        const old = x.place ?? [0, 0, 1, 0], k = c.style?.w ? old[2] / c.style.w : 1;
        const cx = old[0] + old[2] / 2, cy = old[1] + (old[3] || p.h) / 2;
        x.place = middle([cx, cy], p.w * k, p.h * k);
        x.style = { ...style, w: p.w }; x.text = words; x.label = words.split("\n")[0].slice(0, 80);
      } else x.style = style;
    }, how);
  } catch (e) { fail(e); }
}

// Titles that were given other words elsewhere (`Clip::write` in ac-render) get their picture:
// part of the change that did it, no step of its own.
let drawing = false;
export async function redrawOld() {
  const old = () => app.Q?.seq.clips.filter(c => c.style?.old) ?? []; if (drawing || !old().length) return;
  drawing = true;
  try { await loadFonts(); for (const c of old()) await restyle(c.id, { old: undefined }, c.text, seq => saveDrawn(seq)); } catch (e) { fail(e); }
  drawing = false;
}

/* ---- drawings: shapes merged, and outlines drawn with the pen (see `aftercast shape format`) ---- */
const drawnFile = async drawing => (await api("api/shape", { drawing })).file;
// Puts a drawing on as a clip, its middle at `where.point`: sizes are of a frame 1920 wide.
export async function addDrawing(drawing, label, where = {}) {
  try {
    const file = await drawnFile(drawing), w = drawing.w / WIDE, h = drawing.h / tall();
    await put({ file, label, style: { kind: "draw", w, drawing, ...(where.pen && { pen: where.pen }) }, place: middle(where.point ?? [0.5, 0.5], w, h) }, where);
  } catch (e) { fail(e); }
}
export async function redraw(id, drawing) {
  try {
    const file = await drawnFile(drawing);
    change(id, x => { x.file = file; x.style = { ...x.style, drawing }; });
  } catch (e) { fail(e); }
}
export const canMerge = c => c.style?.kind === "shape" || c.style?.kind === "draw";
// A shape on the frame as shapes of a drawing, in pixels of the frame.
function parts(c) {
  const [px, py, pw, ph] = c.place ?? [0, 0, 1, 1];
  const x = px * WIDE, y = py * tall(), w = pw * WIDE, h = (ph || pw) * tall(), rotate = c.rotate ?? 0;
  const s = c.style, box = { x, y, w, h, rotate };
  if (s.kind === "draw") return { type: "group", ...box, view: [s.drawing.w, s.drawing.h], shapes: s.drawing.shapes };
  const fill = s.color, at = (u, v) => `${x + u * w} ${y + v * h}`;
  Object.assign(box, s.color2 && { gradient: [s.color, s.color2], angle: s.angle ?? 0 }, s.outline && { outline: s.outline, outline_width: s.outlineWidth ?? 8 });
  switch (s.shape) {
    case "circle": return { type: "ellipse", ...box, fill };
    case "ring": return { type: "ellipse", x: x + w * 0.035, y: y + h * 0.035, w: w * 0.93, h: h * 0.93, rotate, stroke: w * 0.07, fill };
    case "round": return { type: "rect", ...box, r: Math.min(w, h) * 0.16, fill };
    case "star": return { type: "star", ...box, inner: 0.4, fill };
    case "triangle": return { type: "path", d: `M ${at(0.5, 0)} L ${at(1, 1)} L ${at(0, 1)} Z`, rotate, fill };
    case "arrow": return { type: "path", d: `M ${at(0, 0.36)} L ${at(0.68, 0.36)} L ${at(0.68, 0)} L ${at(1, 0.5)} L ${at(0.68, 1)} L ${at(0.68, 0.64)} L ${at(0, 0.64)} Z`, rotate, fill };
    case "frame": return { type: "rect", x: x + w * 0.03, y: y + w * 0.03, w: w * 0.94, h: h - w * 0.06, rotate, stroke: w * 0.06, fill };
    default: return { type: "rect", ...box, fill };
  }
}
// The corners of a clip's box, turned as it is, in pixels of the frame.
function corners(c) {
  const [px, py, pw, ph] = c.place ?? [0, 0, 1, 1], w = pw * WIDE, h = (ph || pw) * tall(), mx = px * WIDE + w / 2, my = py * tall() + h / 2;
  const a = ((c.rotate ?? 0) * Math.PI) / 180;
  return [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([u, v]) => [mx + (u * w * Math.cos(a) - v * h * Math.sin(a)) / 2, my + (u * w * Math.sin(a) + v * h * Math.cos(a)) / 2]);
}
// The shapes in hand become one: `op` union, subtract, intersect or exclude, the lowest
// first, each of the others merged onto it.
export async function merge(op) {
  const s = copy(), list = s.clips.filter(c => tlx.sel.includes(c.id) && canMerge(c));
  if (list.length < 2) return toast("Pick two or more shapes first (Shift click).");
  try {
    const pts = list.flatMap(corners), x0 = Math.floor(Math.min(...pts.map(p => p[0]))), y0 = Math.floor(Math.min(...pts.map(p => p[1])));
    const w = Math.ceil(Math.max(...pts.map(p => p[0]))) - x0, h = Math.ceil(Math.max(...pts.map(p => p[1]))) - y0;
    const inner = list.map((c, i) => ({ ...parts(c), op: i ? op : "union" }));
    const drawing = { w, h, shapes: [{ type: "group", x: -x0, y: -y0, w: WIDE, h: tall(), view: [WIDE, tall()], shapes: inner }] };
    const file = await drawnFile(drawing), first = list[0];
    const id = "e" + Date.now().toString(36);
    s.clips = s.clips.filter(c => !list.includes(c));
    s.clips.push({ id, track: first.track, start: first.start, end: first.end, file, label: op, style: { kind: "draw", w: w / WIDE, drawing }, place: [x0 / WIDE, y0 / tall(), w / WIDE, h / tall()].map(v => +v.toFixed(4)) });
    tlx.clip = id; tlx.sel = [id];
    await saveSeq(s, "Merged the shapes");
  } catch (e) { fail(e); }
}
// The pen's points (fractions of the frame) as a shape of its own. `smooth`: curves
// through them; `closed`: filled, else a line along them. The points are kept, to be moved
// and bent afterwards: { p: [x, y], a, b } with a and b the handles in and out, from p.
export function penDone(points, { closed = true, smooth = false, color = "#ffffff", width = 12 } = {}) {
  if (points.length < 2) return;
  const P = points.map(([x, y]) => [x * WIDE, y * tall()]), n = P.length, shut = closed && n > 2;
  const at = i => (shut ? P[(i + n) % n] : P[Math.max(0, Math.min(n - 1, i))]);
  const nodes = P.map((p, i) => {
    if (!smooth) return { p };
    const hx = (at(i + 1)[0] - at(i - 1)[0]) / 6, hy = (at(i + 1)[1] - at(i - 1)[1]) / 6;
    return { p, a: [-hx, -hy], b: [hx, hy] };
  });
  const got = penShape(nodes, shut, { fill: color, width });
  return addDrawing(got.drawing, "pen", { point: [(got.x + got.drawing.w / 2) / WIDE, (got.y + got.drawing.h / 2) / tall()], pen: got.pen });
}
// The outline through the nodes, curved where either end of a side has a handle.
export function pathOf(nodes, closed) {
  const plus = (p, v) => [+(p[0] + (v?.[0] ?? 0)).toFixed(1), +(p[1] + (v?.[1] ?? 0)).toFixed(1)];
  let d = `M ${nodes[0].p}`;
  for (let i = 0; i < (closed ? nodes.length : nodes.length - 1); i++) {
    const from = nodes[i], to = nodes[(i + 1) % nodes.length];
    d += from.b || to.a ? ` C ${plus(from.p, from.b)} ${plus(to.p, to.a)} ${to.p}` : ` L ${to.p}`;
  }
  return closed ? d + " Z" : d;
}
// Nodes as a drawing that just holds them: where it begins, and the nodes from there.
export function penShape(nodes, closed, paintAs) {
  const { width = 12, ...look } = paintAs, pad = width * 2;
  const all = nodes.flatMap(({ p, a, b }) => [p, a && [p[0] + a[0], p[1] + a[1]], b && [p[0] + b[0], p[1] + b[1]]].filter(Boolean));
  const x = Math.min(...all.map(q => q[0])) - pad, y = Math.min(...all.map(q => q[1])) - pad;
  const w = Math.ceil(Math.max(...all.map(q => q[0])) - x + pad), h = Math.ceil(Math.max(...all.map(q => q[1])) - y + pad);
  const own = nodes.map(n => ({ ...n, p: [+(n.p[0] - x).toFixed(1), +(n.p[1] - y).toFixed(1)] }));
  const shape = { type: "path", ...look, d: pathOf(own, closed), ...(closed ? {} : { stroke: width }) };
  return { x, y, drawing: { w, h, shapes: [shape] }, pen: { nodes: own, closed } };
}
// A pen's nodes moved: the drawing again, and its box grown or shrunk round the new ones.
export async function reshape(id, nodes) {
  try {
    const c = clipById(id); if (!c?.style?.pen) return;
    const { drawing: was, pen } = c.style, shape = was.shapes[0];
    const got = penShape(nodes, pen.closed, { fill: shape.fill, gradient: shape.gradient, angle: shape.angle, outline: shape.outline, outline_width: shape.outline_width, width: shape.stroke || 12 });
    const file = await drawnFile(got.drawing);
    change(id, x => {
      const [px, py, pw, ph] = x.place ?? [0, 0, 1, 1], sx = pw / was.w, sy = (ph || pw) / was.h;
      x.place = [+(px + got.x * sx).toFixed(4), +(py + got.y * sy).toFixed(4), +(got.drawing.w * sx).toFixed(4), +(got.drawing.h * sy).toFixed(4)];
      x.file = file; x.style = { ...x.style, w: got.drawing.w / WIDE, drawing: got.drawing, pen: got.pen };
    });
  } catch (e) { fail(e); }
}
// Every shape of a drawing with `patch` over how it is painted.
export const restyled = (shapes, patch) => shapes.map(s => (s.type === "group" ? { ...s, shapes: restyled(s.shapes, patch) } : { ...s, ...patch }));
