// OBS, opened by asking, from wherever something needs it.
import { api } from "../lib/api.js";
import { fail } from "../shell/shell.svelte.js";
export const obs = $state({ opening: false, window: {} }); // window: { installed, open, shown }

// OBS runs unseen. Its window, and whether it shows: also changed from its icon in the tray.
export const lookObs = () => api("/api/start/obs/window").then(w => (obs.window = w), () => {});
export function followObs() {
  const see = () => document.hidden || lookObs();
  see(); setInterval(see, 2500); addEventListener("focus", see);
}
const nap = ms => new Promise(r => setTimeout(r, ms));
export async function showObs(show = !obs.window.shown) {
  if (!obs.window.open) {
    if (obs.opening) return;
    await openObs();
    // While it gets ready OBS hides its window again: asked until it stays.
    for (let stays = 0; obs.opening && stays < 2; ) {
      await nap(800); await lookObs();
      if (obs.window.shown) stays++; else { stays = 0; if (obs.window.open) await api("/api/start/obs/window", { show: true }).catch(() => {}); }
    }
    obs.opening = false;
    return;
  }
  obs.window = { ...obs.window, shown: show };
  try { await api("/api/start/obs/window", { show }); } catch (e) { fail(e); }
  setTimeout(lookObs, 600);
}
export async function openObs() {
  if (obs.opening) return;
  obs.opening = true;
  try { await api("/api/start/obs", {}); setTimeout(() => (obs.opening = false), 15000); } catch (e) { obs.opening = false; fail(e); }
}
