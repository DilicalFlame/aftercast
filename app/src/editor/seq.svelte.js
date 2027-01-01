// The timeline over the edit, as the page works it: which clip is in hand, the clips at a
// moment, moving, trimming, splitting and adding them, and the boxes and menus for that.
// Clips keep recording seconds (they stay with their words through cuts); the page draws
// and plays them at the edit's own seconds.
// This is the way in: everything in seq/ is imported from here.
export * from "./seq/clips.svelte.js";
export * from "./seq/curves.js";
export * from "./seq/keys.js";
export * from "./seq/looks.js";
export * from "./seq/ways.js";
export * from "./seq/sound.js";
export * from "./audio/mixer.js";
export * from "./audio/strips.js";
export * from "./seq/change.js";
export * from "./seq/overlay.js";
export * from "./seq/library.js";
export * from "./seq/menus.js";
