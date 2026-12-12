// What the canvas puts on a video: text, shapes and overlays, drawn by the page into a
// picture the render lays on as it is, so the export looks as the canvas does. `style` on
// the clip says how it was drawn, to draw it again.
import { app, ui, api, audio, ax, un, toEdit, saveSeq, fail, toast, start } from "./core.svelte.js";
import { tlx, copy, scenesTrack, change, clipById } from "./seq.svelte.js";

export const fonts = $state({ files: [], families: [], want: 0 });
const title = id => id.split("-").map(w => w[0].toUpperCase() + w.slice(1)).join(" ");
const added = new Set();
// The families there are: each file a face of its family, fetched when it is first drawn.
export async function loadFonts() {
  const got = await api("/api/fonts");
  for (const f of got.files) {
    const m = f.match(/^(.+)-(\d+)-(latin|devanagari)\.woff2$/); if (!m || added.has(f)) continue;
    added.add(f);
    document.fonts.add(new FontFace(title(m[1]), `url(/font/${f})`, { weight: m[2], ...(m[3] === "devanagari" ? { unicodeRange: "U+0900-097F, U+1CD0-1CFF, U+200C-200D, U+25CC, U+A8E0-A8FF" } : {}) }));
  }
  fonts.files = got.files; fonts.want = got.families;
  fonts.families = [...new Set(got.files.map(f => title(f.replace(/-\d+-\w+\.woff2$/, ""))))];
}
export const installFonts = () => start("/api/fonts/install", {});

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
  if (name === "rect" || name === "square" || name === "line") g.fillRect(0, 0, w, h);
  else if (name === "round") { g.roundRect(0, 0, w, h, Math.min(w, h) * 0.16); g.fill(); }
  else if (name === "circle") { g.ellipse(w / 2, h / 2, w / 2, h / 2, 0, 0, 7); g.fill(); }
  else if (name === "ring") { g.lineWidth = w * 0.07; g.ellipse(w / 2, h / 2, w * 0.46, h * 0.46, 0, 0, 7); g.stroke(); }
  else if (name === "triangle") { g.moveTo(w / 2, 0); g.lineTo(w, h); g.lineTo(0, h); g.fill(); }
  else if (name === "star") { for (let i = 0; i < 10; i++) { const a = (i * Math.PI) / 5 - Math.PI / 2, r = i % 2 ? 0.2 : 0.5; g.lineTo(w / 2 + Math.cos(a) * r * w, h * 0.53 + Math.sin(a) * r * h); } g.fill(); }
  else if (name === "arrow") { g.moveTo(0, h * 0.36); g.lineTo(w * 0.68, h * 0.36); g.lineTo(w * 0.68, 0); g.lineTo(w, h / 2); g.lineTo(w * 0.68, h); g.lineTo(w * 0.68, h * 0.64); g.lineTo(0, h * 0.64); g.fill(); }
  else if (name === "frame" || name === "border") { g.lineWidth = (name === "frame" ? 60 : 24) * u * 2; g.strokeRect(0, 0, w, h); }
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
const upload = (url, ext) => api("/api/element", { data: url.slice(url.indexOf(",") + 1), ext });
async function picture(style, text) {
  const p = style.kind === "text" ? await drawText(text || " ", style) : drawn(style);
  const { file } = await upload(p.canvas.toDataURL("image/png"), "png");
  return { file, w: p.w / WIDE, h: p.h / tall() };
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
  return saveSeq(s);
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
export async function restyle(id, patch, text) {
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
    });
  } catch (e) { fail(e); }
}
