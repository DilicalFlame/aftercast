// A key is named in the table of actions (`actions.toml`) and nowhere else: a page asks for it
// by the name of the action, so it goes on being right when the owner changes it.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const root = new URL("../", import.meta.url), files = readdirSync(root, { recursive: true }).map(f => f.replaceAll("\\", "/")).filter(f => /\.(svelte|js)$/.test(f));
const WRITTEN = [
  /\bkey: "(Ctrl [^E]|Shift |Del|[A-Z]")/, // beside an entry of a menu
  /"(Ctrl|Shift) [A-Z]"\]/,
  /title="[^"]*(\((Ctrl [A-Z0-9]|Space|Delete|[A-Z])\)|  (Ctrl|Del))/,
  /<kbd>(Ctrl|Shift|Space|[A-Z]<)/,
];
// A scene of the strip and a card of Home answer to the keys of a list: they have the focus.
const OWN = ["overlays/SceneStrip.svelte", "home/project.js"];
test("no key is written in a page", () => {
  const bad = files.filter(f => !OWN.includes(f)).flatMap(f => readFileSync(new URL(f, root), "utf8").split("\n").filter(l => WRITTEN.some(w => w.test(l))).map(l => `${f}: ${l.trim().slice(0, 120)}`));
  assert.deepEqual(bad, []);
});
test("keys of the whole page go through the table", () => {
  const OTHER = ["live/Ready.svelte", "editor/shorts/Words.svelte", "editor/Stage.svelte", "settings/Keys.svelte"]; // digits for a list, words chosen, a point in hand, the key being given
  const bad = files.filter(f => !OTHER.includes(f)).filter(f => { const t = readFileSync(new URL(f, root), "utf8"); return /<svelte:(window|document)[^>]*onkeydown/s.test(t) && !/\b(onKey|editKey)\(/.test(t); });
  assert.deepEqual(bad, []);
});
