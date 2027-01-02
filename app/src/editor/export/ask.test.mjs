import test from "node:test";
import assert from "node:assert/strict";
import { askOf, bytes, during, mixed, partOf } from "./ask.js";

const at = { marks: [2.00049, 5], clip: null, now: 7.5 }, want = { preset: "send", size: null, fps: 24, quality: null, rate: null, part: "marks", tracks: true, chapters: true, about: { maker: "Asha" } };
const send = { id: "send", name: "Small", for: "x", picture: "h264", size: 720 }, wav = { id: "wav", name: "WAV" };

test("only what differs is asked for", () => {
  assert.deepEqual(askOf(want, send, at, { title: "Sea", maker: "" }), { preset: "send", from: 2, to: 5, fps: 24, about: { title: "Sea", maker: "Asha" } });
  assert.deepEqual(askOf({ ...want, preset: "wav", part: "all", chapters: false }, wav, at, {}), { preset: "wav", tracks: true, no_chapters: true, about: { maker: "Asha" } });
});
test("a part that is not there is the whole, and a frame is one picture", () => {
  assert.deepEqual(partOf("clip", at), {});
  assert.deepEqual(partOf("frame", at), { from: 7.5, frame: true });
});
test("one's own is the preset with the changes", () => assert.deepEqual(mixed(send, want, "Class"), { ...send, name: "Class", fps: 24 }));
test("in words", () => { assert.equal(bytes(47.4e6), "47 MB"); assert.equal(during(75), "a minute"); assert.equal(during(300), "5 minutes"); });
