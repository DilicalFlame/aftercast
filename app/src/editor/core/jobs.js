// The work that runs: started, followed to its end, and told in words.
import { SUGGEST, canAsk, chatTick, sendAsk } from "./claude.js";
import { panelShown } from "./panels.svelte.js";
import { load, show } from "./project.js";
import { api, app, esc, fail, toast, ui } from "./state.svelte.js";
import { loadPublish, loadVideos, wantPicture, wantScrub } from "./videos.js";

/* ---- jobs ---- */
let again = null, polling = false, label = ""; // the last job asked for
// The whole video with its shorts is two jobs and one export: one bar goes through both.
const FIRST = 0.65;
const inOne = job => ({ ...job, fraction: job.kind === "video" && ui.next ? job.fraction * FIRST : job.kind === "videos" && ui.after ? FIRST + (1 - FIRST) * job.fraction : job.fraction });
const saw = { job: 0, claude: 0 }; // the work this page saw run, by its number: when it ends, that is told
export async function start(path, body) {
  const claude = path === "api/assistant";
  try {
    if (!claude) { again = [path, body || {}]; label = ""; }
    const got = await api(path, body || {}), who = claude ? "claude" : "job";
    app[who] = claude ? got : inOne(got); saw[who] = got.id; poll();
  } catch (e) { fail(e); }
}
// The same for work that is started already: over when it is.
export async function follow(job) {
  again = null; app.job = inOne(job); saw.job = job.id; poll(); while (saw.job === job.id || polling) await new Promise(r => setTimeout(r, 200));
}
export const canContinue = path => !!again && again[0] === path;
export const startAgain = () => again && start(...again);
export async function poll() {
  if (polling) return; polling = true;
  try {
    for (;;) {
      const job = await api("api/job"), claude = job.claude;
      // A step of Prepare ended and the next began: where the steps stand is read again.
      if (job.kind === "prepare" && job.label !== label && app.P?.open) { label = job.label; app.S = await api("api/settings"); }
      app.job = inOne(job); app.claude = claude;
      if (claude.running) await chatTick();
      // Each video of an export shows as exported, and plays, once it is.
      const ready = job.batch?.filter(e => e.state === "done").length;
      if (job.running && job.kind === "videos" && app.V && ready !== label) { label = ready; await loadVideos(); }
      const over = [];
      for (const [who, work] of [["job", job], ["claude", claude]]) {
        if (work.running) saw[who] = work.id;
        else if (saw[who] && work.id >= saw[who]) { saw[who] = 0; over.push(work); }
      }
      for (const work of over) await ended(work);
      if (!job.running && !claude.running && !saw.job && !saw.claude) break;
      if (!over.length) await new Promise(r => setTimeout(r, 400));
    }
  } catch (e) { return fail(e); } finally { polling = false; }
}
async function ended(job) { // what comes after it: said, shown, or the next thing started
  try {
    if (job.kind === "videos") ui.after = false;
    const claude = job.kind === "assistant", first = job.kind === "prepare" && !job.error && !job.stopped && !app.P?.ready;
    if (job.stopped) toast(`${job.kind === "export" ? "Export stopped. The last file is kept." : claude ? "Stopped. The cuts so far are kept." : `Stopped while ${esc(doing(job).replace(/^./, x => x.toLowerCase()))}. What was done is kept.`}${again && !claude ? '<button class="tx go" data-again="1">Continue</button>' : ""}`, false, 12000);
    else if (job.error && job.kind === "prepare" && ui.view === "prepare") {} // the page says it itself
    else if (job.error) toast(esc(job.error.split("\n")[0]), true);
    else if (["export", "video", "videos"].includes(job.kind) && !ui.next) {
      ui.exported = job.kind;
      if (ui.view !== "edit" || !panelShown("export")) toast(`Exported.${ui.view === "edit" ? '<button class="tx" data-out="1">See it</button>' : ""}`, false, 9000);
    }
    // A recording of sound alone has its picture now: Videos cuts shorts from it. Asked for after
    // an error too: a clip that was not found is told as one, and the rest is made.
    if (["video", "preview"].includes(job.kind) && !job.stopped && !app.P?.picture) { ui.pic = ""; ui.scrub = false; wantPicture(); }
    if (job.stopped || job.error) {}
    else if (job.kind === "preview") toast("Preview ready.");
    else if (!["picture", "calibrate", "export", "video", "videos", "motion", "loud"].includes(job.kind)) toast("Done.");
    if (job.kind === "calibrate") { await loadPublish(); if (!job.error && !job.stopped) toast(`Measured: the video runs ${(app.Pub.offset_ms / 1000).toFixed(1)} s behind. The chapters are moved.`); }
    if (job.kind === "picture") { ui.pic = job.error || job.stopped ? "" : "ok"; if (ui.pic) wantScrub(); }
    await load();
    if (job.kind === "preview" && ui.toVideos) { // asked for Videos: it opens on the small picture
      ui.toVideos = false;
      if (!job.stopped && app.P?.videos) show("videos");
    }
    // The storyboard found its pictures: the preview to watch is made next.
    if (job.kind === "fill" && !job.error && !job.stopped && app.Q?.seq.clips.length) return start("api/seq/render", { draft: true });
    if (ui.next && !claude) { // an export asked for while the video was being made
      const ids = ui.next, go = !job.error && !job.stopped; ui.after = go && job.kind === "video";
      if (go) await start("api/videos/export", { ids });
      ui.next = null; // only now: until then the first one is not the end of it
      if (go) return;
    }
    if (claude && app.V) await loadVideos();
    if (first && app.P.ready) { // prepared for the first time: on to the edit, by Claude first if asked
      show("edit");
      if (app.S.first_edit && canAsk() && !app.A.turns.length && !app.P.ops.length) sendAsk(SUGGEST[0]);
    }
  } catch (e) { fail(e); }
}
export const stop = () => api("api/stop", {}).catch(fail);
export const stopClaude = () => api("api/stop", { claude: true }).catch(fail);
// Whether the running job is an export: it is shown and stopped by the Export buttons.
export const exporting = () => !!app.job?.running && ["export", "videos", "video"].includes(app.job.kind);
export async function setting(body) { try { app.S = await api("api/settings", body); } catch (e) { fail(e); } }
/* ---- what the running job is at, in words: the server names its steps for itself ---- */
const STEPS = {
  ingest: "Taking in the recording", vod: "Getting YouTube's copy", calibrate: "Measuring the delay", audio: "Reading the sound", clean: "Cleaning the voice",
  vocab: "Gathering terms", transcribe: "Writing the words", correct: "Fixing terms", emotion: "Reading emotion", voice: "Reading tone of voice", silence: "Finding silences",
  git: "Reading commits", frames: "Saving frames", ocr: "Reading the screen", activity: "Reading activity", segments: "Finding chapters", secrets: "Checking for secrets",
  dry: "Taking out the echo", studio: "Taking out noise and room", fetching: "Fetching what it needs",
  voices: "Telling voices apart", translating: "Translating", listening: "Listening for sounds",
  index: "Indexing", library: "Adding to the library", pauses: "Finding pauses", chunks: "Finding lines", assistant: "Claude is editing",
  downloading: "Downloading", probe: "Reading files", scenes: "Finding scenes", thumbs: "Making thumbnails", caption: "Describing files", embed: "Making files findable",
  "finding pictures": "Finding pictures", "finding sounds": "Finding sounds", Storyboard: "Drawing the storyboard", Draft: "Rendering a draft", Rendering: "Rendering",
};
const KINDS = {
  prepare: "Preparing", export: "Exporting", videos: "Exporting", video: "Making the video", preview: "Making the preview", picture: "Getting the picture ready",
  fill: "Finding pictures and sounds", hear: "Hearing again", split: "Splitting the line", calibrate: "Measuring the delay", motion: "Animating", loud: "Measuring the loudness", take: "Working on your voice", who: "Telling voices apart", translate: "Translating", sounds: "Listening for sounds",
  assets: "Updating the library", assistant: "Claude is working",
};
export function doing(job) {
  if (job.kind === "videos") {
    const n = job.batch?.length ?? 0, over = job.batch?.filter(e => ["done", "failed", "stopped"].includes(e.state)).length ?? 0;
    return n > 1 ? `Exporting, ${over} of ${n} done` : "Exporting";
  }
  // The steps inside an export or a render are ffmpeg's business.
  const own = ["export", "video", "preview", "picture", "split", "assistant", "loud"].includes(job.kind);
  return (!own && STEPS[job.label]) || KINDS[job.kind] || "Working";
}
