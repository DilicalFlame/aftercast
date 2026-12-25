import { already } from "./live.svelte.js";
// The engine's checks in the app's words. `stops`: nothing starts while it fails.
const WORDS = {
  "Config valid": null, "YouTube signed in, broadcast resolved": null, "OBS streaming": null, "Shell hook seen in last 24 h": null, "Overlay server listening": null,
  "Templates found": { label: "Description is written", bad: "The description has a mistake" },
  "liveChatId present": { label: "Chat is connected", bad: "The chat is off", why: "Turn on live chat for this stream in YouTube Studio", fix: { say: "Open YouTube Studio", url: "https://studio.youtube.com" } },
  "OBS connected": { label: "OBS is connected", bad: "OBS is closed", why: "Nothing can be sent without it", fix: { say: "Open OBS", do: "obs" } },
  "OBS scenes exist": { label: "The scenes are there", bad: "A scene is missing in OBS", fix: { say: "Choose the scenes", do: "settings/streaming/main" } },
  "OBS recording": { label: "OBS is recording", bad: "OBS is not recording", why: "Your copy is what you edit later", fix: { say: "Start recording", do: "rec" } },
  "YouTube broadcast ready": { label: "YouTube is ready", bad: "YouTube is not ready", why: "Finish setting up this stream in YouTube Studio", fix: { say: "Open YouTube Studio", url: "https://studio.youtube.com" } },
  "YouTube receiving video": { label: "YouTube receives the video", bad: "YouTube receives nothing" },
  "Recording into the session": { label: "The recording goes to this session", wait: "OBS keeps it in its own folder" },
  "Mic live": { label: "The microphone is on", bad: "The microphone is off", fix: { say: "Turn it on", do: "mic" } },
  "Quota remaining >= reserve": { label: "YouTube has room for today", bad: "Too little left of YouTube for today", why: "It starts over at midnight in California" },
  "Key capture running": { label: "Key presses are shown", bad: "Key presses cannot be read" },
};
export function checks(v) {
  return v.checks.flatMap(c => {
    const w = WORDS[c.label];
    if (w === null) return [];
    if (!w) return [{ label: c.label, state: c.state, detail: c.detail, stops: true }];
    const quiet = c.label === "Recording into the session" ? (v.obs.scenes.length ? w.wait : "") : /^starts with/.test(c.detail) ? (v.kind === "record" ? "Starts when you record" : "Starts when you go live") : "";
    return [{
      label: c.state === "fail" ? w.bad ?? w.label : w.label, state: c.state, stops: c.label !== "OBS recording" || !already(v),
      detail: c.state === "fail" ? (["Templates found", "OBS scenes exist", "Key capture running"].includes(c.label) ? c.detail : w.why ?? "") : c.state === "wait" ? quiet : c.label === "Mic live" ? c.detail : "",
      fix: c.state === "fail" ? w.fix : null,
    }];
  }).toSorted((a, b) => ORDER[a.state] - ORDER[b.state]);
}
const ORDER = { fail: 0, wait: 1, ok: 2 };
