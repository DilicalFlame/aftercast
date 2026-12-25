// What is said of a project, the same on Home, in the lists and in its series.
import { clock } from "./time.js";

const COLOURS = ["sky", "rose", "moss", "marigold"];
// The series by slug, each with the colour it was given, or one that stays the same.
export function seriesOf(H) {
  const order = (H?.series ?? []).map(s => s.slug).sort();
  return new Map((H?.series ?? []).map(s => [s.slug, { ...s, colour: s.colour ?? COLOURS[order.indexOf(s.slug) % 3] }]));
}
export const tint = colour => `--c: var(--${colour ?? "sky"}); --on: var(--on-${colour ?? "sky"}); --ring: var(--${colour ?? "sky"}-ring); --ct: var(--${colour ?? "sky"}-text)`;

export const title = (p, series) => p.title || `${series.get(p.series)?.name ?? "Project"} ${String(p.episode).padStart(2, "0")}`;

// How far it is, 0 to 3, what that is called, and how it is shown.
export function stands(p) {
  if (p.live) return { far: 0, say: "Live now", how: "red" };
  if (p.failed) return { far: p.prepared ? 2 : 1, say: "A step failed", how: "red" };
  if (p.exported) return { far: 3, say: "Exported", how: "done" };
  if (p.cuts) return { far: 2, say: "Being edited", how: "next" };
  if (p.found) return { far: 2, say: `${p.found} ${p.found === 1 ? "short" : "shorts"} found`, how: "" };
  if (p.lines || p.prepared) return { far: 1, say: "Ready to edit", how: "next" };
  if (p.clips) return { far: 0, say: "Not edited", how: "dim" };
  return { far: 0, say: "Add the recording", how: "" };
}
export const size = b => b >= 2 ** 30 ? (b / 2 ** 30).toFixed(1) + " GB" : b >= 2 ** 20 ? Math.round(b / 2 ** 20) + " MB" : Math.ceil(b / 1024) + " KB";
export const length = p => (p.seconds ? clock(p.seconds) : "");

export const LANGUAGES = [["hi", "Hindi"], ["en", "English"], ["auto", "Find out"]];
export const language = code => LANGUAGES.find(l => l[0] === code)?.[1] ?? code;
