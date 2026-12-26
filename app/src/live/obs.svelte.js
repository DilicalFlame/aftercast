// OBS, opened by asking, from wherever something needs it.
import { api } from "../lib/api.js";
import { fail } from "../shell/shell.svelte.js";
export const obs = $state({ opening: false });
export async function openObs() {
  if (obs.opening) return;
  obs.opening = true;
  try { await api("/api/start/obs", {}); setTimeout(() => (obs.opening = false), 15000); } catch (e) { obs.opening = false; fail(e); }
}
