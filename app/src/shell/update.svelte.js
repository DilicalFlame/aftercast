// A newer version of the app: what the app found (crates/ac-app/src/update.rs).
import { api } from "../lib/api.js";
import { fail, say } from "./shell.svelte.js";

export const U = $state({ v: null, going: false });
export const look = async () => { try { U.v = await api("/app/update"); } catch { /* it stays as it was */ } };
export async function follow() {
  await look();
  const v = U.v?.version;
  if (v && localStorage.version && localStorage.version !== v) say(`Aftercast is ${v} now`);
  if (v) localStorage.version = v;
  setInterval(look, 5 * 60 * 1000);
}
export async function again() { try { await api("/app/update", { do: "look" }); U.v = { ...U.v, looking: true, failed: null }; } catch (e) { fail(e); } }
export async function install() {
  // The tabs come back after it, also for who does not keep them.
  localStorage.back = "1"; U.going = true;
  try { await api("/app/update", { do: "install" }); } catch (e) { delete localStorage.back; U.going = false; fail(e); await look(); }
}
