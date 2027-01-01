// The overlays of a scene and the sources OBS has in it: what they are, where, and every change
// to them, each with its way back. Overlays are kept in aftercast.toml, sources in OBS.
import { api } from "../lib/api.js";
import { say, fail, go } from "../shell/shell.svelte.js";
import { L, send, tell } from "../live/live.svelte.js";
import { frameBox, itemBox, toFrame, toItem } from "./geometry.js";

export { clamp as clampTo } from "./geometry.js";

export const ALL = ""; // no scene of OBS: every overlay there is
const prefs = () => { try { return JSON.parse(localStorage.overlays) ?? {}; } catch { return {}; } };
class Store {
  d = $state(null); // frames, order, pack, skins, plugins, bar, sound, as the engine gave them
  scene = $state(ALL);
  picks = $state.raw([]); // keys of the chosen layers, the last chosen last
  items = $state([]); // the sources of the scene, as OBS lists them
  canvas = $state.raw([1920, 1080]); // OBS's own size
  kinds = $state.raw([]); // the sources this OBS can make
  source = $state(null); // settings and filters of the chosen source
  folders = $state({}); // { scene: { list: [{ id, name, open }], of: { layer: id } } }
  hidden = $state({}); // overlays not looked at in ALL
  tried = $state.raw(null); // { id, skin }: a look seen without wearing it
  view = $state({ pictures: true, sound: false, ruler: false, grid: 0, snap: true, keep: true, back: "#15171c", ...prefs() });
  past = $state.raw([]);
  next = $state.raw([]);
  part = $state(); // the part of the right side that is open
  zoom = $state(1); // 1: all of the picture fits
  clip = $state.raw([]); // sources copied, to paste into this scene or another
}
export const O = new Store();
export const see = more => { Object.assign(O.view, more); localStorage.overlays = JSON.stringify(O.view); };

const TITLES = { brb: "Break screen", latency: "Delay", starting: "Starting soon", alert: "Super Chat", toast: "Notices" };
const ICONS = { question: "chat", alert: "heart", status: "list", brb: "cup", keys: "keys", captions: "cc", now: "flag", chapters: "book", latency: "clock", starting: "play", toast: "bell", clock: "clock" };
const KINDS = [[/dshow|av_capture|v4l2/, "cam"], [/monitor|display|screen|desktop_capture|xshm|pipewire/, "screen"], [/window|game|xcomposite/, "window"], [/browser/, "globe"], [/text/, "text"], [/image|slideshow/, "pic"], [/ffmpeg|vlc/, "film"], [/color/, "drop"], [/input_capture/, "mic"], [/output_capture/, "vol"], [/scene/, "layers"], [/group/, "folder"]];
export const plugin = id => O.d.plugins.find(p => p.id === id);
export const title = id => TITLES[id] ?? plugin(id)?.name ?? id[0].toUpperCase() + id.slice(1);
export const icon = id => ICONS[id] ?? "globe";
export const iconOf = kind => KINDS.find(([k]) => k.test(kind))?.[1] ?? "layers";
export const heard = kind => /input_capture|output_capture/.test(kind); // sound: nothing to see

export const linked = () => !!L.v?.obs.scenes.length;
export const u = () => 1920 / (O.canvas[0] || 1920);

// The layers of the scene, the front one first: { key, id, name, icon, overlay, item, on, locked }.
export function layers() {
  if (!O.d) return [];
  const own = id => ({ key: "o:" + id, overlay: id, name: title(id), icon: icon(id) });
  if (O.scene === ALL) return O.d.order.filter(id => O.d.frames[id] && plugin(id)).map(id => ({ ...own(id), on: !O.hidden[id], locked: false }));
  const of = new Map((L.v?.obs.items ?? []).filter(i => i.scene === O.scene && i.overlay && O.d.frames[i.overlay]).map(i => [i.id, i.overlay])), seen = new Set();
  return [...O.items].sort((a, b) => b.index - a.index).map(item => {
    const id = of.get(item.id), first = id && !seen.has(id);
    if (first) seen.add(id);
    return { ...(first ? own(id) : { key: "s:" + item.id, name: item.source, icon: iconOf(item.kind) }), item, on: item.enabled, locked: item.locked };
  });
}
export const layer = key => layers().find(l => l.key === key);
export const picked = () => { const all = layers(); return O.picks.map(k => all.find(l => l.key === k)).filter(Boolean); };
export function pick(key, more = false) {
  O.picks = key === null ? [] : !more ? [key] : O.picks.includes(key) ? O.picks.filter(k => k !== key) : [...O.picks, key];
}
export const docked = l => !!l.overlay && O.d.frames[l.overlay].dock;
// A whole screen covers everything: among all overlays it shows while it is the chosen one.
const WHOLE = ["brb", "starting"];
export const shown = l => l.on && !docked(l) && !(O.scene === ALL && WHOLE.includes(l.overlay) && !O.picks.includes(l.key));

// ---- an overlay's frame: its own, with what the look it wears changes of it ----
const PLACE = ["x", "y", "width", "height", "size", "rotate", "align", "bg", "opacity"];
const REST = ["skin", "dock", "hide_when", "mute", "sound", "shuffle", "pin"];
const own = id => plugin(id) && !plugin(id).replaces; // an added overlay has one place for all its looks
export const looks = id => O.d.skins[id] ?? [];
export function worn(id) {
  const s = O.d.frames[id].skin || O.d.pack, list = looks(id);
  return !list.length || list.includes(s) ? s : list[0];
}
export function frame(id) { const f = O.d.frames[id]; return { ...f, ...f.skins?.[worn(id)] }; }
function lay(id, more) {
  const f = O.d.frames[id];
  for (const k of REST) if (k in more) f[k] = more[k];
  const place = Object.fromEntries(PLACE.filter(k => k in more).map(k => [k, more[k]]));
  if (!Object.keys(place).length) return;
  if (own(id)) Object.assign(f, place);
  else f.skins = { ...f.skins, [worn(id)]: { ...f.skins?.[worn(id)], ...place } };
}
const keepFrame = (id, more) => send("/engine/edit/frames", { name: id, ...more, ...(!own(id) && { for_skin: worn(id) }) });

// ---- changes, and back ----
export function run(again, back) {
  again();
  O.past = [...O.past, { again, back }].slice(-200); O.next = [];
}
export function undo() { const s = O.past.at(-1); if (!s) return; O.past = O.past.slice(0, -1); O.next = [...O.next, s]; s.back(); }
export function redo() { const s = O.next.at(-1); if (!s) return; O.next = O.next.slice(0, -1); O.past = [...O.past, s]; s.again(); }

export function setFrame(id, more) {
  const was = slid ?? Object.fromEntries(Object.keys(more).map(k => [k, frame(id)[k]])); slid = null;
  const set = to => { lay(id, to); keepFrame(id, to); };
  run(() => set(more), () => set(was));
}
// On the way of a slide: seen here only.
let slid = null;
export function slideFrame(id, more) { slid ??= Object.fromEntries(Object.keys(more).map(k => [k, frame(id)[k]])); lay(id, more); }
export function reset(id) { // place, settings and parts as they came, for the look it wears
  const p = plugin(id), skin = worn(id), place = Object.fromEntries(PLACE.map(k => [k, $state.snapshot(frame(id)[k])])), params = $state.snapshot(p.params_in_effect), parts = $state.snapshot(p.parts_saved[skin]);
  run(async () => {
    await send("/engine/edit/frames", { name: id, reset: true, ...(!own(id) && { for_skin: skin }) });
    if (p.params.length) await send("/engine/edit/plugin", { id, reset: true });
    if (parts) await send("/engine/edit/plugin-parts", { id, skin, parts: null });
    load();
  }, async () => {
    await keepFrame(id, place);
    for (const { key, default: d } of p.params) if (JSON.stringify(params[key]) !== JSON.stringify(d)) await send("/engine/edit/plugin", { id, key, value: params[key] });
    if (parts) await send("/engine/edit/plugin-parts", { id, skin, parts });
    load();
  });
}

// ---- sources of OBS: each change shows here at once, and goes out a few times a second ----
const ITEM = ["x", "y", "scale_x", "scale_y", "rotation", "crop", "blend", "enabled", "locked"], BOUNDS = ["x", "y", "rotation", "bounds_w", "bounds_h", "blend", "enabled", "locked"];
let quiet = 0, waiting = new Map(), going = 0, soon = 0;
const flush = () => { going = 0; for (const [id, w] of waiting) tell("edit_item", { scene: w.scene, id, edit: w.edit }); waiting.clear(); hush(); };
const hush = (ms = 1500) => { quiet = Date.now() + ms; clearTimeout(soon); soon = setTimeout(take, ms + 20); };
function editItem(scene, id, edit) {
  const item = scene === O.scene && O.items.find(i => i.id === id);
  if (item) Object.assign(item, edit);
  waiting.set(id, { scene, edit: { ...waiting.get(id)?.edit, ...edit } });
  hush();
  going ||= setTimeout(flush, 60);
}
// What OBS says it has, but not for a moment after a change of ours, so that nothing jumps back.
export function take() {
  const e = L.v?.editing;
  if (!e || Date.now() < quiet) return;
  if (e.scene.scene === O.scene && O.scene !== ALL) {
    O.canvas = e.scene.canvas; O.kinds = e.scene.input_kinds;
    if (JSON.stringify(e.scene.items) !== JSON.stringify(O.items)) O.items = structuredClone(e.scene.items);
    if (expected && Date.now() < expected.until) {
      const made = O.items.find(i => !expected.ids.has(i.id));
      if (made) { expected = null; const l = layers().find(l => l.item?.id === made.id); pick(l.key); }
    }
  }
  if (JSON.stringify(e.source) !== JSON.stringify(O.source)) O.source = structuredClone(e.source);
}
let expected = null; // the next new source gets chosen
export const expect = () => { expected = { ids: new Set(O.items.map(i => i.id)), until: Date.now() + 6000 }; quiet = 0; };

// ---- a layer of either kind ----
export const box = l => (l.overlay ? frameBox(frame(l.overlay)) : itemBox(l.item, u()));
export function put(l, b, scale = false) { // on the way: not kept, no way back
  if (l.overlay) lay(l.overlay, toFrame(frame(l.overlay), b, scale));
  else editItem(O.scene, l.item.id, toItem(l.item, b, u()));
}
export const edit = (l, change) => editItem(O.scene, l.item.id, change);
const placed = l => l.overlay ? $state.snapshot(frame(l.overlay)) : Object.fromEntries((l.item.bounds ? BOUNDS : ITEM).map(k => [k, $state.snapshot(l.item[k])]));
// Layers changed together by `fn`, on their own or at the end of a drag: hold them, then keep.
export const hold = list => list.map(l => [l, placed(l)]);
export function keep(held) {
  const scene = O.scene, now = held.map(([l]) => placed(layers().find(x => x.key === l.key) ?? l));
  if (held.every(([, was], i) => JSON.stringify(was) === JSON.stringify(now[i]))) return;
  const set = to => held.forEach(([l], i) => {
    if (!l.overlay) return editItem(scene, l.item.id, to[i]);
    const place = Object.fromEntries(PLACE.map(k => [k, to[i][k]]));
    lay(l.overlay, place); keepFrame(l.overlay, place);
  });
  run(() => set(now), () => set(held.map(h => h[1])));
}
export function change(list, fn) { const held = hold(list.filter(l => !l.locked)); held.forEach(([l], i) => fn(l, i)); keep(held); }
// Several boxes into others: align(), spread() and the like.
export function arrange(list, fn, scale = false) {
  const free = list.filter(l => !l.locked && !docked(l));
  if (!free.length) return;
  const to = fn(free.map(box));
  change(free, (l, i) => to[i] && put(l, to[i], scale));
}

export function show(list, on) {
  if (O.scene === ALL) return run(() => list.forEach(l => (O.hidden[l.overlay] = !on)), () => list.forEach(l => (O.hidden[l.overlay] = on)));
  const scene = O.scene, set = v => list.forEach(l => editItem(scene, l.item.id, { enabled: v }));
  run(() => set(on), () => set(!on));
}
export function lock(list, on) {
  const scene = O.scene, held = list.filter(l => l.item), set = v => held.forEach(l => editItem(scene, l.item.id, { locked: v }));
  if (held.length) run(() => set(on), () => set(!on));
}

// ---- order: 0 is the front ----
function seat(key, to) {
  const all = layers(), at = all.findIndex(l => l.key === key);
  if (at < 0 || at === to) return;
  const [l] = all.splice(at, 1);
  all.splice(to, 0, l);
  if (l.item) {
    all.forEach((x, i) => (x.item.index = all.length - 1 - i));
    tell("edit_item", { scene: O.scene, id: l.item.id, edit: { index: all.length - 1 - to } }); hush();
  }
  if (!l.overlay) return;
  // The overlays have one order for all scenes: those of this one change places among themselves.
  const here = all.filter(x => x.overlay).map(x => x.overlay), next = [...here];
  const order = O.d.order.map(id => (here.includes(id) ? next.shift() : id));
  if (order.join() !== O.d.order.join()) { O.d.order = order; send("/engine/edit/order", { order }); }
}
export function stack(l, to) {
  const all = layers(), was = all.findIndex(x => x.key === l.key), at = Math.max(0, Math.min(all.length - 1, to));
  if (at !== was) run(() => seat(l.key, at), () => seat(l.key, was));
}
export const front = list => [...list].reverse().forEach(l => stack(l, 0));
export const behind = list => list.forEach(l => stack(l, 1e6));

// ---- more, fewer ----
const edited = (l, edit) => tell("edit_item", { scene: O.scene, id: l.item.id, edit });
export function remove(list) {
  for (const l of list) edited(l, { remove: true });
  O.items = O.items.filter(i => !list.some(l => l.item.id === i.id)); O.picks = [];
  hush(400);
}
export function copy(list) { const free = list.filter(l => l.item && !l.overlay); if (!free.length) return say("An overlay is in a scene once"); expect(); for (const l of free) edited(l, { duplicate: true }); }
// Copied here, pasted in the scene that is open then: the same sources, where they were.
export function clipOf(list) { O.clip = list.filter(l => l.item).map(l => ({ scene: O.scene, id: l.item.id, overlay: l.overlay, name: l.name })); if (O.clip.length) say(O.clip.length > 1 ? `${O.clip.length} copied` : `${O.clip[0].name} is copied`); }
export function paste() {
  if (!O.clip.length || O.scene === ALL) return;
  const here = layers().map(l => l.overlay), can = O.clip.filter(c => !c.overlay || !here.includes(c.overlay));
  if (!can.length) return say("An overlay is in a scene once");
  expect(); for (const c of can) tell("edit_item", { scene: c.scene, id: c.id, edit: { duplicate: true, to: O.scene } });
}
export function rename(l, name) {
  const was = l.item.source, to = (from, name) => { const i = O.items.find(i => i.source === from); if (i) i.source = name; tell("edit_item", { scene: O.scene, id: l.item.id, edit: { source: from, name } }); hush(); };
  run(() => to(was, name), () => to(name, was));
}
export const free = base => { let n = base, i = 2; const taken = new Set([...L.v.obs.scenes, ...L.v.obs.items.map(x => x.source)]); while (taken.has(n)) n = `${base} ${i++}`; return n; };
export function add(kind, name, settings = {}) { expect(); tell("add_source", { scene: O.scene, kind, name, settings }); }
export function addOverlay(id, scene = O.scene) { if (scene === O.scene) expect(); return tell("add_overlay", { scene, overlay: id }); }

// ---- a source's own settings and filters ----
export function editSource(name, more) { hush(1200); return tell("edit_source", { source: name, edit: more }); }

// ---- an overlay's settings ----
export function setParam(id, key, value, kept = true) {
  const p = plugin(id), was = $state.snapshot(p.params_in_effect[key]);
  if (!kept) { p.params_in_effect[key] = value; return; }
  const set = v => { p.params_in_effect[key] = v; send("/engine/edit/plugin", { id, key, value: v }); };
  run(() => set(value), () => set(held ?? was)); held = null;
}
let held = null; // what a slide started from
export const from = v => (held ??= v);
export function setBar(more) {
  const was = Object.fromEntries(Object.keys(more).map(k => [k, $state.snapshot(O.d.bar[k])])), set = v => { Object.assign(O.d.bar, v); send("/engine/edit/options", v); };
  run(() => set(more), () => set(was));
}
export function setSound(more) { // { enabled | volume | skin }
  const NAME = { enabled: "sound", volume: "volume", skin: "sound_skin" };
  const [k, v] = Object.entries(more)[0], was = O.d.sound[k], set = v => { O.d.sound[k] = v; send("/engine/edit/options", { [NAME[k]]: v }); };
  run(() => set(v), () => set(was));
}
export function wear(id, skin) { // the bar's look is that of each part in it
  const ids = id === "status" ? ["status", ...O.d.order.filter(x => O.d.frames[x]?.dock)] : [id], was = ids.map(x => O.d.frames[x].skin);
  const set = to => ids.forEach((x, i) => { O.d.frames[x].skin = to[i]; send("/engine/edit/frames", { name: x, skin: to[i] }); });
  O.tried = null;
  run(() => set(ids.map(() => skin)), () => set(was));
}
export function wearAll(skin) {
  const was = O.d.pack, set = s => { O.d.pack = s; send("/engine/edit/pack", { skin: s }); };
  run(() => set(skin), () => set(was));
}
export function setParts(id, parts) {
  const p = plugin(id), skin = worn(id), was = $state.snapshot(p.parts_saved[skin]) ?? null;
  const set = v => { p.parts_saved = { ...p.parts_saved, [skin]: v ?? {} }; send("/engine/edit/plugin-parts", { id, skin, parts: v }); };
  run(() => set(parts), () => set(was));
}

// ---- the status bar ----
const BAR = ["now", "brb", "latency", "chapters", "toast"];
export const dockable = id => BAR.includes(id) || !!(own(id) && plugin(id).dock);
export function bar() { const all = O.d.order.filter(id => dockable(id) && O.d.frames[id]), order = O.d.bar.order.filter(id => all.includes(id)); return [...order, ...all.filter(id => !order.includes(id))]; }

// ---- what an overlay's page is told, as CSS variables ----
const FLEX = { left: "flex-start", center: "center", right: "flex-end" };
export const rgb = hex => (/^#[0-9a-f]{6}$/i.test(hex ?? "") ? [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)) : null);
export function vars(id, f = frame(id)) {
  const bg = f.bg || O.d.theme_bg, c = rgb(bg);
  return {
    "--x": f.x + "px", "--y": f.y + "px", "--w": f.width + "px", "--h": f.height + "px", "--s": f.size / 100, "--r": f.rotate + "deg",
    "--align": FLEX[f.align], "--text-align": f.align, "--bg": c ? `rgb(${c.join(" ")} / ${f.opacity}%)` : bg, "--bg-solid": c ? `rgb(${c.join(" ")})` : bg,
    "--skin": O.tried?.id === id ? O.tried.skin : worn(id), "--hide": f.hide_when.join(" ") || "none", "--mute": +f.mute, "--sound-file": f.sound || "none", "--shuffle": +f.shuffle,
  };
}
export function barVars(all) {
  const F = O.d.frames, ids = bar(), each = fn => ids.map(id => `${id}=${fn(id)}`).join(" ") || "none", list = l => l.join(" ") || "none", b = O.d.bar;
  const look = id => { const s = O.tried?.id === id ? O.tried.skin : F[id].skin || O.d.pack; return SEGMENT.includes(s) ? s : "nvim"; };
  return {
    "--docked": list(O.d.order.filter(id => F[id]?.dock)), "--bar-hidden": list(all.filter(l => docked(l) && !l.on).map(l => l.overlay)), "--seg-skins": each(look),
    "--dock-labels": list(ids.filter(own).map(id => `${id}=${plugin(id).params_in_effect.dock_label === false ? "" : plugin(id).dock.replace(/ /g, "_")}`)),
    "--bar-order": list(ids), "--bar-animate": +b.animate, "--bar-marquee": +b.marquee, "--bar-speed": b.speed, "--bar-extras": list(b.extras),
    "--sound": +O.d.sound.enabled, "--volume": O.d.sound.volume, "--sound-skin": O.d.sound.skin,
    "--seg-pins": each(id => +F[id].pin), "--seg-aligns": each(id => frame(id).align), "--seg-opacities": each(id => frame(id).opacity),
  };
}
export const SEGMENT = ["nvim", "clean", "broadcast", "glass", "minimal"];

// ---- folders ----
export const folders = () => (O.folders[O.scene] ??= { list: [], of: {} });
export const folderKey = l => (l.overlay ? l.key : "s:" + l.item.source);
export const inFolder = l => { const f = O.folders[O.scene]; const id = f?.of[folderKey(l)]; return f?.list.find(x => x.id === id); };
export const keepFolders = () => send("/engine/edit/layers", { folders: $state.snapshot(O.folders) });
export function file(list, id) { const f = folders(); for (const l of list) { if (id) f.of[folderKey(l)] = id; else delete f.of[folderKey(l)]; } keepFolders(); }
export function newFolder(list) { const id = "f" + Date.now(); folders().list.push({ id, name: "New folder", open: true }); file(list, id); return id; }
export function unfold(id) { const f = folders(); f.list = f.list.filter(x => x.id !== id); for (const k in f.of) if (f.of[k] === id) delete f.of[k]; keepFolders(); }

// ---- open, and follow ----
export async function load() {
  try {
    const [d, l] = await Promise.all([api("/engine/edit/frames"), api("/engine/edit/layers")]);
    O.folders = l.folders ?? {}; O.d = d;
  } catch (e) { fail(e); }
}
export function open(scene) {
  if (scene === O.scene) return;
  O.scene = scene; O.items = []; O.picks = []; quiet = 0;
  watchAll(); take();
}
// The scenes changed, here or in OBS: the one that is edited goes on under its new name, one just
// made is opened, and in place of one that is gone comes the one that is on.
let known = [], coming = null;
export const awaitScene = name => { coming = { name, until: Date.now() + 8000 }; };
export function scenesNow(names, on) {
  const was = known; known = names;
  if (!names.length || !was.length) return;
  const gone = was.filter(s => !names.includes(s)), made = names.filter(s => !was.includes(s));
  if (gone.length) { O.past = []; O.next = []; load(); } // their steps back are to scenes that are not there
  if (coming && made.includes(coming.name) && Date.now() < coming.until) { coming = null; open(made[0]); }
  else if (gone.includes(O.scene)) open(gone.length === 1 && made.length === 1 ? made[0] : names.includes(on) ? on : names[0]);
}
// From a page that shows a scene, to changing it.
export function editScene(scene) {
  go("overlays/" + encodeURIComponent(scene));
  if (O.d && scene !== O.scene) open(scene);
}
export function watchAll() {
  if (!linked()) return;
  if (O.scene !== ALL) tell("watch_scene", { scene: O.scene });
  const one = picked(), l = one.length === 1 && one[0];
  if (l && l.item && !l.overlay) tell("watch_source", { source: l.item.source });
  else if (!one.length && O.scene !== ALL) tell("watch_source", { source: O.scene }); // its filters
}
