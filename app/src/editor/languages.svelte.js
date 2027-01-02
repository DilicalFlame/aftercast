// The words of the project in other languages: which there are, which one is shown beside the
// lines, and how one is made.
import { api, app, fail, start, toast } from "./core.svelte.js";

class Languages {
  all = $state.raw([]); // [code, what it calls itself], of every one there can be
  said = $state(""); // the recording's own
  made = $state.raw([]); // { code, name, lines: { n: { text, old, pace, level } }, left }
  video = $state(false); // the project has a video on YouTube
  beside = $state(localStorage.getItem("language-beside") ?? "");
}
export const langs = new Languages();
export const nameOf = code => langs.all.find(l => l[0] === code)?.[1] ?? code;
const took = got => Object.assign(langs, { all: got.all, said: got.said, made: got.made, video: got.video });

let asked = 0;
export async function loadLanguages() {
  const me = ++asked, got = await api("api/languages").catch(() => null);
  if (got && me === asked) took(got);
}
export const beside = () => langs.made.find(l => l.code === langs.beside);
export function showBeside(code) { langs.beside = code; localStorage.setItem("language-beside", code); }
// By Claude where it is on this computer, else by the model that reads the transcript.
export const byClaude = () => !!app.A?.claude && localStorage.getItem("translate-by") !== "model";
export const setBy = claude => localStorage.setItem("translate-by", claude ? "claude" : "model");
export function make(code) { showBeside(code); return start("api/languages", { code, claude: byClaude() }); }
export const write = (code, n, text) => api("api/languages/line", { code, n, text }).then(took, fail);
export const remove = code => api("api/languages/remove", { code }).then(got => { took(got); if (langs.beside === code) showBeside(""); }, fail);
export async function toYouTube(codes, yes = false) {
  try { const got = await api("api/languages/youtube", { codes, yes }); if (got.sent) toast(`On YouTube: ${got.sent.join(", ")}`); return got; } catch (e) { fail(e); }
}
