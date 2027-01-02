// An export of videos: more can be added while it runs, several are made at once.
import { app, start } from "../core.svelte.js";

export const batching = () => !!app.job?.running && app.job.kind === "videos";
export const inBatch = id => (batching() ? (app.job.batch ?? []).find(e => e.id === id && ["waiting", "preparing", "making"].includes(e.state)) : undefined);
const STATES = { waiting: "Waiting", done: "Done", failed: "Failed", stopped: "Stopped" };
export const progress = e => (["making", "preparing"].includes(e.state) ? `Exporting ${Math.round(e.fraction * 100)}%` : STATES[e.state]);
export const exportThese = ids => start("api/videos/export", { ids }); // whatever runs, it is next

