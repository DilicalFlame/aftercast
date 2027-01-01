// Claude: the owner's own Claude Code, or a model at Groq, working through aftercast's commands.
import { tick } from "svelte";
import { times } from "../md.js";
import { audio } from "../player.js";
import { doing, start } from "./jobs.js";
import { pickOn, reveal, setPick } from "./lines.js";
import { openPanel } from "./panels.svelte.js";
import { seekTo } from "./playback.js";
import { apply, loadSeq } from "./project.js";
import { api, app, clock, esc, fail, nr, q, toast, ui } from "./state.svelte.js";
import { ax, lineAt, toEdit, total, un } from "./time.js";
import { loadVideos } from "./videos.js";

/* ---- Claude: the owner's own Claude Code, working through aftercast's commands ---- */
export const SUGGEST = [
  "Edit the whole recording: cut the retakes and false starts, keeping the later take.",
  "Look for retakes that are still in the edit.",
  "Read the joins of the cuts and tell me which may sound wrong.",
];
// Who answers: the Claude chosen, or a model at Groq (`groq:<model>`). Without Claude Code, Groq's first.
export const groqModels = () => (app.S?.keys?.length ? app.S.agent_models : []);
export const theModel = () => (ui.model.startsWith("groq:") || app.A?.claude || !groqModels().length ? ui.model : "groq:" + groqModels()[0]);
// Keys go to the shortcuts wherever the focus is, except where text is typed. A control
// that was clicked lets go of the focus, so Space does not press it again.
export const typingIn = e => !!e.target.closest?.("textarea, [contenteditable], input:not([type=range], [type=checkbox], [type=radio])");
export const letGo = e => e.target.closest?.("button, select, input")?.blur();
export const canAsk = () => (theModel().startsWith("groq:") ? groqModels().length > 0 : !!app.A?.claude);
// Claude waits only for work that writes the lines or the timeline too, not for an export.
export const askBusy = () => !!app.claude?.running || (!!app.job?.running && ["prepare", "split", "hear", "fill"].includes(app.job.kind));
// The clock the player shows: how it says a second of the recording, and the way back.
export const shown = { get end() { return app.P?.ready ? total() : undefined; }, show: t => clock(ax(t), 0), source: un, go: t => { seekTo(t); reveal(lineAt(t) || 1, true); } };
export function sendAsk(text, video, how = shown) {
  const prompt = (text ?? ui.draft).trim(), pictures = text === undefined ? ui.pasted : [];
  if (!prompt && !pictures.length) return;
  if (pictures.length && theModel().startsWith("groq:")) return toast("Groq cannot see pictures. Choose Claude", true);
  if (askBusy()) return toast(app.claude?.running ? "Claude is still working" : esc(doing(app.job)) + ". Ask when that is done");
  // Where the playhead is goes along each time, so "this clip" and "here" say which.
  const at = video?.source ?? audio.currentTime, here = app.P?.ready ? { at, edit: toEdit(at), picked: nr.picked() } : undefined;
  const body = { prompt, here, pictures: pictures.map(p => p.slice(p.indexOf(",") + 1)), times: app.P?.ready && !(video && "motion" in video) ? times(prompt, how).map(([t, at]) => [t, how.source(at)]) : [], fresh: ui.fresh, model: theModel(), ...(video ? (video.board ? { board: true } : "motion" in video ? { motion: video.motion, motion_at: video.at } : { video }) : pickOn() && !ui.noScope ? { range: [...ui.pick] } : {}) };
  if (ui.fresh && app.A) app.A = { ...app.A, turns: [] };
  ui.fresh = false; if (text === undefined) { ui.draft = ""; ui.pasted = []; } if (!video) openPanel("assistant");
  start("api/assistant", body);
}
export function askAbout(a, b) { setPick(a, b); ui.noScope = false; openPanel("assistant"); tick().then(() => q("#askbox")?.focus()); }
export async function chatTick() { // while Claude works: what it did so far, and its cuts as they come
  app.A = await api("api/assistant");
  if (app.P?.ready && app.A.ops !== app.P.ops.length) apply(await api("api/project"));
  if (ui.view === "videos") await loadVideos(); // what it does to a video shows as it goes
  if (ui.view === "edit" && app.Q) await loadSeq(); // and what it lays on the timeline
}
/* ---- the prompts kept for Claude ---- */
export async function prompts(body) { try { app.Prompts = await api("api/prompts", body); return true; } catch (e) { fail(e); return false; } }
export const keepPrompt = text => prompts({ save: { id: "", title: text.trim().split(/\s+/).slice(0, 6).join(" ").slice(0, 60), text: text.trim() } }).then(ok => ok && toast("Kept in Prompts."));
prompts();
