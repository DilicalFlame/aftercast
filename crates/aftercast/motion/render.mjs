// aftercast motion: draws an animation page one frame at a time in headless Chrome or Edge
// (the DevTools protocol, over Node's own WebSocket) and hands the frames to ffmpeg.
//
//   node render.mjs '<options as JSON>'
//
// The page contract: window.renderAt(t) draws second t (it may return a promise),
// window.TOTAL is the length in seconds, window.ready resolves once fonts and pictures are
// in, window.EVENTS lists the beats [{name, t}] for the sound, window.SIZE is [w, h]
// (default [1920, 1080]). A page with a canvas #c is read from the canvas; any other page
// is a screenshot of the window, so plain HTML and CSS animate too. ?scale=2 draws 4K.
//
// Modes: info, stills, sheet, video, board. Every mode prints one JSON line at the end.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { readFileSync, writeFileSync, mkdirSync, existsSync, statSync, rmSync } from "node:fs";
import { resolve, dirname, relative, extname, join, sep } from "node:path";
import { tmpdir } from "node:os";
import { setTimeout as wait } from "node:timers/promises";

const o = JSON.parse(process.argv[2]);
const page = resolve(o.page), root = resolve(o.root || dirname(page));
const rel = relative(root, page).split(sep).join("/");
const say = s => process.stderr.write(s + "\n");

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".json": "application/json",
  ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".webp": "image/webp", ".gif": "image/gif", ".svg": "image/svg+xml",
  ".ttf": "font/ttf", ".otf": "font/otf", ".woff": "font/woff", ".woff2": "font/woff2", ".mp4": "video/mp4", ".webm": "video/webm",
  ".wav": "audio/wav", ".mp3": "audio/mpeg", ".m4a": "audio/mp4", ".glb": "model/gltf-binary", ".gltf": "model/gltf+json" };
// The page's folder, served as a site would be, so fonts, pictures and modules load.
const server = createServer((req, res) => {
  const p = resolve(join(root, decodeURIComponent(req.url.split("?")[0])));
  if ((p !== root && !p.startsWith(root + sep)) || !existsSync(p) || statSync(p).isDirectory()) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { "Content-Type": TYPES[extname(p).toLowerCase()] || "application/octet-stream" });
  res.end(readFileSync(p));
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const site = `http://127.0.0.1:${server.address().port}`;

// Each run its own port and profile: two renders never share a browser.
const port = 9300 + (process.pid % 600), profile = join(tmpdir(), `aftercast-motion-${process.pid}`);
const browser = spawn(o.browser, ["--headless=new", ...(o.gpu ? ["--enable-gpu", "--ignore-gpu-blocklist"] : ["--disable-gpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"]),
  "--hide-scrollbars", "--mute-audio", "--force-color-profile=srgb", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  "--window-size=1920,1080", "about:blank"], { stdio: "ignore" });
let target;
for (let i = 0; i < 160 && !target; i++) {
  try { target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(t => t.type === "page"); } catch { await wait(250); }
}
if (!target) { say("the browser did not start: " + o.browser); process.exit(1); }
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
let id = 0; const waiting = new Map();
ws.onmessage = e => { const m = JSON.parse(e.data); if (waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); } };
const send = (method, params = {}) => new Promise(r => { const i = ++id; waiting.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async x => {
  const m = await send("Runtime.evaluate", { expression: x, awaitPromise: true, returnByValue: true });
  if (m.error) throw new Error(m.error.message);
  if (m.result.exceptionDetails) throw new Error(m.result.exceptionDetails.exception?.description || m.result.exceptionDetails.text);
  return m.result.result.value;
};
const errors = [];
await send("Runtime.enable");
ws.addEventListener("message", e => {
  const m = JSON.parse(e.data);
  if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
  if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") errors.push(m.params.args.map(a => a.value ?? a.description).join(" "));
});
const finish = (code, result) => {
  try { ws.close(); } catch {}
  browser.kill(); server.close();
  setTimeout(() => { try { rmSync(profile, { recursive: true, force: true }); } catch {} }, 500);
  if (result) console.log(JSON.stringify({ ...result, errors }));
  process.exitCode = code;
};

async function open(url, w, h, scale) {
  await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: scale, mobile: false });
  await send("Page.navigate", { url });
  for (let i = 0; i < 100; i++) {
    await wait(150);
    try { if (await ev("document.readyState === 'complete' && typeof window.renderAt === 'function'")) break; } catch {}
  }
  await ev("Promise.resolve(window.ready).then(() => true)");
}
// The size the page asks for, read once at scale 1.
async function info() {
  await open(`${site}/${rel}?t=0&scale=1`, 1920, 1080, 1);
  return ev(`({ total: +window.TOTAL || 0, size: window.SIZE || [1920, 1080], canvas: !!document.getElementById('c'),
    events: (window.EVENTS || []).map(e => ({ name: String(e.name), t: +e.t })) })`);
}
// One frame, as base64: from the canvas, or a screenshot of the window.
async function frame(t, png, canvas) {
  await ev(`Promise.resolve(window.renderAt(${t})).then(() => new Promise(r => requestAnimationFrame(() => r(true))))`);
  if (!canvas) {
    const m = await send("Page.captureScreenshot", png ? { format: "png" } : { format: "jpeg", quality: 92 });
    return m.result.data;
  }
  const len = await ev(`(window.__f = document.getElementById('c').toDataURL(${png ? "'image/png'" : "'image/jpeg', 0.94"}).split(',')[1]).length`);
  let b64 = "";
  for (let at = 0; at < len; at += 4e6) b64 += await ev(`window.__f.slice(${at}, ${at + 4e6})`);
  return b64;
}
// A page of labelled pictures (a contact sheet, a storyboard), drawn by the same browser.
async function shoot(html, out, width) {
  const tmp = join(dirname(resolve(out)), `.sheet-${process.pid}.html`);
  writeFileSync(tmp, html);
  await send("Emulation.setDeviceMetricsOverride", { width, height: 600, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: "file:///" + tmp.split(sep).join("/") });
  await wait(300); await ev("Promise.all([...document.images].map(i => i.decode().catch(() => {}))).then(() => document.fonts.ready).then(() => true)");
  const h = await ev("document.documentElement.scrollHeight");
  await send("Emulation.setDeviceMetricsOverride", { width, height: h, deviceScaleFactor: 1, mobile: false });
  const m = await send("Page.captureScreenshot", { format: "jpeg", quality: 88, captureBeyondViewport: true });
  writeFileSync(out, Buffer.from(m.result.data, "base64"));
  rmSync(tmp, { force: true });
}
const esc = s => String(s ?? "").replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const clock = t => `${Math.floor(t / 60)}:${(t % 60).toFixed(2).padStart(5, "0")}`;

try {
  const I = await info();
  const [W, H] = I.size;
  if (o.mode === "info") { finish(0, I); }
  else if (o.mode === "stills") {
    mkdirSync(o.out, { recursive: true });
    const scale = o.scale || 1;
    await open(`${site}/${rel}?t=0&scale=${scale}`, W, H, I.canvas ? 1 : scale);
    const files = [];
    for (const t of o.times) {
      const f = join(o.out, `${t.toFixed(2)}.jpg`);
      writeFileSync(f, Buffer.from(await frame(t, false, I.canvas), "base64")); files.push(f);
    }
    finish(0, { files, total: I.total });
  } else if (o.mode === "sheet") {
    // Small frames spread over the stretch, each with its time: the whole animation at a glance.
    const [a, b] = o.range || [0, I.total], n = o.count || 12;
    const times = Array.from({ length: n }, (_, i) => +(a + (b - a) * (n === 1 ? 0 : i / (n - 1)) * 0.999).toFixed(3));
    await open(`${site}/${rel}?t=0&scale=0.5`, W, H, I.canvas ? 1 : 0.5);
    const pics = [];
    for (const t of times) pics.push([t, await frame(t, false, I.canvas)]);
    const cols = o.cols || 4, cw = 480;
    const ch = Math.round(cw * H / W);
    await shoot(`<!doctype html><meta charset=utf-8><style>body{margin:0;background:#111;font:13px system-ui;color:#ddd}
      .g{display:grid;grid-template-columns:repeat(${cols},${cw}px);gap:6px;padding:6px}.c{position:relative}img{width:${cw}px;height:${ch}px;display:block;background:#000}
      b{position:absolute;left:6px;top:5px;background:#000a;padding:1px 6px;font-weight:600}</style><div class=g>${pics.map(([t, d]) =>
      `<div class=c><img src="data:image/jpeg;base64,${d}"><b>${t.toFixed(2)} s</b></div>`).join("")}</div>`, o.out, cols * (cw + 6) + 6);
    finish(0, { file: o.out, times });
  } else if (o.mode === "board") {
    // A storyboard: one numbered panel a shot, its time, its line, what moves and how it becomes the next.
    const sb = o.board, shots = sb.shots || [];
    const pics = [];
    if (I.total > 0) {
      await open(`${site}/${rel}?t=0&scale=0.5`, W, H, I.canvas ? 1 : 0.5);
      for (const s of shots) pics.push(await frame(s.still ?? (s.from + Math.min((s.to - s.from) / 2, 1.2)), false, I.canvas));
    }
    // Each shot's frame by itself too, for the app's row of scenes.
    const each = join(dirname(resolve(o.out)), "shots"); rmSync(each, { recursive: true, force: true }); mkdirSync(each, { recursive: true });
    pics.forEach((p, i) => writeFileSync(join(each, `${i + 1}.jpg`), Buffer.from(p, "base64")));
    const pw = 440, ph = Math.round(pw * H / W);
    await shoot(`<!doctype html><meta charset=utf-8><style>body{margin:0;background:#0d0d10;color:#eee;font:15px/1.45 system-ui;padding:34px 30px}
      h1{margin:0 0 4px;font-size:34px;font-weight:600;letter-spacing:-.02em}.sub{color:#999;margin-bottom:22px;max-width:1700px}
      .g{display:grid;grid-template-columns:repeat(4,${pw}px);gap:28px 24px}.f{position:relative;width:${pw}px;height:${ph}px;background:#1a1a1f;overflow:hidden}
      .f img{width:100%;height:100%;object-fit:cover;display:block}.n{position:absolute;left:10px;top:9px;width:38px;height:38px;background:#fff;color:#000;
      font-weight:700;font-size:19px;display:grid;place-items:center}.t{color:#777;font-size:13px;margin-top:9px}.b{font-weight:600;font-size:18px;margin:2px 0 3px}
      .l{color:#8fa8ff}.d{color:#bbb}.m{color:#f2cf55;font-size:14px;margin-top:5px}.i{color:#3ee0a0;font-size:14px;margin-top:5px}</style>
      <h1>${esc(sb.title || "Storyboard")}</h1><div class=sub>${esc(sb.note || "")} Blue: the line. Yellow: what moves. Green: how the shot becomes the next.</div>
      <div class=g>${shots.map((s, i) => `<div><div class=f>${pics[i] ? `<img src="data:image/jpeg;base64,${pics[i]}">` : ""}<div class=n>${i + 1}</div></div>
      <div class=t>${clock(s.from)} to ${clock(s.to)}</div><div class=b>${esc(s.title)}</div>${s.line ? `<div class=l>${esc(s.line)}</div>` : ""}
      <div class=d>${esc(s.what)}</div>${s.moves ? `<div class=m>${esc(s.moves)}</div>` : ""}${s.into ? `<div class=i>into ${i + 2 <= shots.length ? i + 2 : "the end"}: ${esc(s.into)}</div>` : ""}</div>`).join("")}</div>`,
      o.out, 4 * pw + 3 * 24 + 60);
    finish(0, { file: o.out, shots: shots.length });
  } else if (o.mode === "video") {
    const fps = o.fps || 25, scale = o.scale || 1, alpha = !!o.alpha;
    const [a, b] = o.range || [0, I.total];
    if (!(b > a)) throw new Error("the page gives no length: set window.TOTAL");
    const first = Math.round(a * fps), last = Math.round(b * fps);
    await open(`${site}/${rel}?t=0&scale=${scale}&fps=${fps}`, W, H, I.canvas ? 1 : scale);
    if (alpha && !I.canvas) await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    const venc = alpha ? ["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le", "-vendor", "apl0"]
      : ["-c:v", "libx264", "-preset", "medium", "-crf", String(o.crf ?? 16), "-pix_fmt", "yuv420p", "-movflags", "+faststart"];
    const aud = o.audio ? ["-ss", String(a), "-i", o.audio, "-map", "0:v", "-map", "1:a", ...(alpha ? ["-c:a", "pcm_s16le"] : ["-c:a", "aac", "-b:a", "320k"])] : [];
    mkdirSync(dirname(resolve(o.out)), { recursive: true });
    const ff = spawn(o.ffmpeg, ["-y", "-loglevel", "error", "-f", "image2pipe", "-framerate", String(fps), "-c:v", alpha ? "png" : "mjpeg", "-i", "-",
      ...aud, ...venc, "-t", String((last - first) / fps), resolve(o.out)], { stdio: ["pipe", "ignore", "pipe"] });
    let err = ""; ff.stderr.on("data", d => (err += d));
    const closed = new Promise((ok, no) => ff.on("close", c => (c === 0 ? ok() : no(new Error(err || "ffmpeg failed")))));
    const t0 = Date.now();
    for (let f = first; f < last; f++) {
      const data = Buffer.from(await frame(f / fps, alpha, I.canvas), "base64");
      if (!ff.stdin.write(data)) await new Promise(r => ff.stdin.once("drain", r));
      if ((f - first) % fps === 0) say(`frame ${f - first}/${last - first}`);
    }
    ff.stdin.end(); await closed;
    finish(0, { file: o.out, frames: last - first, fps, seconds: (Date.now() - t0) / 1000 });
  } else throw new Error("no mode " + o.mode);
} catch (e) { say(String(e.message || e)); finish(1, { error: String(e.message || e) }); }
