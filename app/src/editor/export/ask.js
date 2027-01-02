// What an export is asked for, from what is chosen in the panel, and how it is told in words.

// The part of the video as from and to, in its own seconds. `at` has what there is to choose from:
// the marks [in, out], the clip in hand [on, off] and the playhead.
export function partOf(part, at) {
  const r2 = s => Math.round(s * 1000) / 1000;
  if (part === "marks" && at.marks) return { from: r2(at.marks[0]), to: r2(at.marks[1]) };
  if (part === "clip" && at.clip) return { from: r2(at.clip[0]), to: r2(at.clip[1]) };
  return part === "frame" ? { from: r2(at.now), frame: true } : {};
}
// What is asked of the core: only what differs from the preset.
export function askOf(want, preset, at, about) {
  const ask = { preset: want.preset, ...partOf(want.part, at), about: { ...about, ...want.about } };
  for (const k of ["size", "fps", "quality", "rate"]) if (preset?.picture && want[k] != null) ask[k] = want[k];
  if (want.tracks && !preset?.picture && !ask.frame) ask.tracks = true;
  if (preset?.notes && want.mark?.trim()) ask.mark = want.mark.trim();
  if (!want.chapters) ask.no_chapters = true;
  return ask;
}
// The preset with what was changed about it, to keep.
export const mixed = (preset, want, name) => ({ ...preset, name, for: preset.for, ...Object.fromEntries(["size", "fps", "quality", "rate"].filter(k => want[k] != null).map(k => [k, want[k]])) });

// Kinds of picture whose fineness is chosen: the others are as fine as they are.
export const graded = preset => ["h264", "h265", "av1", "vp9"].includes(preset?.picture);
export const fine = q => (q <= 15 ? "As recorded" : q <= 20 ? "Fine" : q <= 25 ? "Good" : q <= 30 ? "Smaller" : "Rough");
export const bytes = b => (b >= 1e9 ? (b / 1e9).toFixed(1) + " GB" : b >= 1e6 ? Math.round(b / 1e6) + " MB" : Math.max(1, Math.round(b / 1e3)) + " KB");
export const during = s => (s < 2 ? "a second" : s < 55 ? `${Math.round(s)} seconds` : s < 90 ? "a minute" : s < 5400 ? `${Math.round(s / 60)} minutes` : `${(s / 3600).toFixed(1)} hours`);
