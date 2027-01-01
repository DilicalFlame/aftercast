import assert from "node:assert/strict";
import { test } from "node:test";
import { differ } from "./differ.js";

const was = { fps: 30, tracks: [{ id: "v1", name: "Scenes" }], clips: [{ id: "a", start: 0, opacity: 0.5 }, { id: "b", start: 4 }] };
const now = fn => { const s = structuredClone(was); fn(s); return s; };

test("a change to one thing is told by its fields", () => {
  assert.deepEqual(differ(was, now(s => { s.clips[0].start = 1; delete s.clips[0].opacity; })), { do: "set", id: "a", set: { start: 1, opacity: null } });
  assert.deepEqual(differ(was, now(s => { s.tracks[0].off = true; })), { do: "track", id: "v1", set: { off: true } });
  assert.deepEqual(differ(was, now(s => { s.voice = 0.8; })), { do: "whole", set: { voice: 0.8 } });
});
test("more than that goes as the whole timeline", () => {
  assert.equal(differ(was, now(() => {})), "same");
  assert.equal(differ(was, now(s => { s.clips[0].start = 1; s.clips[1].start = 5; })), null);
  assert.equal(differ(was, now(s => { s.clips.pop(); })), null);
  assert.equal(differ(was, now(s => { s.clips.reverse(); })), null);
});
