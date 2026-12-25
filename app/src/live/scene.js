// The scenes and what is on them, as they are named to the streamer.
import { overlay } from "./live.svelte.js";
const PARTS = [["keys", "Keys"], ["question", "Question"], ["status", "Status bar"], ["captions", "Captions"]];
export const connected = v => v.obs.scenes.length > 0;
// The scene on air with its sources, then the overlays that can be off: { name, on, flip }.
export function parts(v, tell) {
  const scene = v.state.scene ?? v.scenes.main;
  const own = v.obs.items.filter(i => i.scene === scene && !i.overlay);
  const seen = new Set();
  return [
    ...own.filter(i => !seen.has(i.source) && seen.add(i.source)).map(i => ({ name: i.source, on: i.enabled, flip: () => tell("source", { source: i.source, scene, visible: !i.enabled }) })),
    ...PARTS.map(([id, name]) => ({ name, on: overlay(v, id), flip: () => tell("overlay", { name: id, on: !overlay(v, id) }) })),
  ];
}
