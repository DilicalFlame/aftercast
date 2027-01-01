// The scenes and what is on them, as they are named to the streamer.
import { iconOf } from "../overlays/store.svelte.js";
import { overlay } from "./live.svelte.js";
const PARTS = [["keys", "Keys", "keys"], ["question", "Question", "chat"], ["status", "Status bar", "clock"], ["captions", "Captions", "cc"]];
export const connected = v => v.obs.scenes.length > 0;
// The overlays that can be off, in every scene and so first, then the sources of the one on air: { name, icon, on, flip }.
export function parts(v, tell) {
  const scene = v.state.scene ?? v.scenes.main;
  const own = v.obs.items.filter(i => i.scene === scene && !i.overlay);
  const seen = new Set();
  return [
    ...PARTS.map(([id, name, icon]) => ({ id, name, icon, on: overlay(v, id), flip: () => tell("overlay", { name: id, on: !overlay(v, id) }) })),
    ...own.filter(i => !seen.has(i.source) && seen.add(i.source)).map(i => ({ name: i.source, icon: iconOf(i.kind ?? ""), on: i.enabled, flip: () => tell("source", { source: i.source, scene, visible: !i.enabled }) })),
  ];
}
