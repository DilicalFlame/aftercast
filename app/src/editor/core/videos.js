// The picture to look at, the videos cut from the recording, and what the stream shows on YouTube.
import { start } from "./jobs.js";
import { kept, setPick } from "./lines.js";
import { show } from "./project.js";
import { api, app, fail, ui } from "./state.svelte.js";
import { lineAt } from "./time.js";

/* ---- what the stream shows on YouTube ---- */
export async function loadPublish() { try { app.Pub = await api("api/publish"); } catch (e) { fail(e); } }
export async function publish(path, body) { try { app.Pub = await api("api/publish/" + path, body); return true; } catch (e) { fail(e); return false; } }
export const readClock = text => String(text).trim().split(":").reduce((s, x) => s * 60 + parseFloat(x), 0); // 1:22:05.2, or 82:05
/* ---- the picture: the recording itself, or a copy of it the page can jump about in ---- */
// The small copy to drag the playhead through: asked for once the picture is there. Asking starts its making.
export async function wantScrub(name = app.P?.name) {
  if (ui.scrub || name !== app.P?.name) return;
  const got = await fetch("media/scrub", { headers: { Range: "bytes=0-0" } }).catch(() => null);
  if (got?.ok) ui.scrub = true;
  else if (got?.status === 409) setTimeout(() => wantScrub(name), 15000);
}
export async function wantPicture() {
  if (ui.pic || !app.P?.ready) return;
  const got = await fetch("media/video", { headers: { Range: "bytes=0-0" } }).catch(() => null);
  if (!got) return;
  if (got.ok) { ui.pic = "ok"; wantScrub(); }
  else if (got.status !== 409) ui.pic = "none";
  else if (!app.job?.running) { ui.pic = "making"; start("api/picture"); }
}
export const short = it => (it.kind === "short" && !it.vertical ? { ...it, vertical: { x: 0.5 } } : it); // shorts are upright
/* ---- the videos cut from the recording ---- */
// The edit is the open video's: its stretches are what is left, and a cut there is a cut in it.
// The full video is the edit of the whole recording.
export const scoped = () => (ui.view === "videos" ? ui.video ?? "full" : ui.film);
export const openFilm = id => { ui.film = id; show("edit"); }; // with all there is to edit it with
export const filmOf = id => app.V?.items.find(x => x.item.id === id) ?? null;
export async function manyVideos(ids, change) { try { app.V = await api("api/videos/many", { ids, ...change }); return true; } catch (e) { fail(e); return false; } } // the same for all of them, in one step
export async function loadVideos() { try { app.V = await api("api/videos"); } catch (e) { fail(e); } }
export async function keepVideo(item) { try { return (app.V = await api("api/videos", { item })); } catch (e) { fail(e); } }
export async function videoFrom(a, b, into) { // the selection: a video of its own, or one more stretch of the open one
  const range = { start: +a.toFixed(2), end: +b.toFixed(2), speed: 1 };
  if (!app.V) await loadVideos();
  const open = into && app.V?.items.find(x => x.item.id === ui.video)?.item;
  const title = kept(lineAt(a) || 1, lineAt(b)).map(c => c.t).join(" ").slice(0, 60).trim() || "Untitled";
  const got = await keepVideo(open ? { ...open, ranges: [...open.ranges, range] }
    : short({ id: "", kind: b - a <= (app.V?.short_max_s ?? 60) ? "short" : "clip", title, slug: "", ranges: [range], keys_overlay: true, captions: true }));
  if (!got) return;
  ui.board = false; if (!open) ui.video = got.items[got.items.length - 1].item.id;
  setPick(null); show("videos");
}
