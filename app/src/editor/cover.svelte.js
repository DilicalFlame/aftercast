// The cover of a recording with no picture, and the ways to make it a video.
import { app, api, fail, keepVideo, loadVideos, toast } from "./core.svelte.js";
import { pick, saveScene } from "./seq.svelte.js";
import { seriesOf } from "../lib/projects.js";

export const cover = $state({ series: "", colour: "rose", number: "", title: "" });
let asked = "";
export async function loadCover() {
  if (asked === app.P.name) return;
  asked = app.P.name;
  const H = await api("/api/projects").catch(() => null), p = H?.projects.find(p => p.name === app.P.name);
  if (!p) return;
  const s = seriesOf(H).get(p.series), name = s?.name ?? "", own = (p.title || "").trim();
  // "Saturday Diaries 07" is the series and its number: said once, not twice.
  const n = own.startsWith(name) && own.slice(name.length).trim().match(/^#?(\d+)$/);
  Object.assign(cover, { series: name, colour: s?.colour, number: "#" + (n ? +n[1] : p.episode), title: n || own === name ? "" : own });
}

// One picture from beginning to end.
export const withPicture = () => pick(false, a => saveScene({ asset: a.id, label: (a.caption || a.title || "").slice(0, 80) }));

// The cover itself drawn as a picture, with the words said shown over it.
export async function withCover() {
  try {
    await document.fonts.load("800 400px Gabarito");
    const css = getComputedStyle(document.documentElement), v = k => css.getPropertyValue("--" + k).trim(), c = cover.colour ?? "sky";
    const cv = Object.assign(document.createElement("canvas"), { width: 1920, height: 1080 }), g = cv.getContext("2d");
    g.fillStyle = v(c); g.fillRect(0, 0, 1920, 1080);
    g.strokeStyle = g.fillStyle = v(c + "-ring"); g.lineWidth = 240; g.beginPath(); g.arc(1560, 540, 450, 0, 7); g.stroke();
    g.beginPath(); g.arc(1560, 540, 140, 0, 7); g.fill();
    g.fillStyle = v("on-" + c); g.textBaseline = "top";
    g.font = '700 60px Figtree, "Anek Devanagari"'; g.fillText(cover.series, 130, 130, 1100);
    g.font = "800 400px Gabarito"; g.fillText(cover.number, 115, 220);
    g.font = '700 84px Gabarito, "Anek Devanagari"'; g.fillText(cover.title, 130, 660, 1200);
    const body = await new Promise(done => cv.toBlob(done, "image/png"));
    const r = await fetch("api/import?name=cover.png", { method: "POST", headers: { "x-aftercast": "1" }, body });
    if (!r.ok) throw new Error(await r.text());
    const name = (await r.json()).name;
    const f = (await api("api/import")).files.find(f => f.name === name);
    await saveScene({ file: f.file, label: "The cover" });
    if (!app.V) await loadVideos();
    const full = app.V?.items.find(x => x.item.kind === "full")?.item;
    if (full && !full.captions) await keepVideo({ ...full, captions: true });
    toast("It is a video now.");
  } catch (e) { fail(e); }
}
