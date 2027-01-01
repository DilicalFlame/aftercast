<script>
  // The tab of the overlays: what is on the picture of each scene, changed where it is. It needs
  // OBS and the overlays running, so it starts them when no stream, recording or rehearsal does.
  import { onMount, untrack } from "svelte";
  import { fail, go } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import { pathsOf } from "../lib/api.js";
  import { L, leave, start, tell as order, want as need } from "../live/live.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { innerHeight, innerWidth } from "svelte/reactivity/window";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Ring from "../ui/Ring.svelte";
  import Dock from "./Dock.svelte";
  import Inspect from "./Inspect.svelte";
  import Layers from "./Layers.svelte";
  import Picture from "./Picture.svelte";
  import Tools from "./Tools.svelte";
  import { ALL, O, add, addOverlay, behind, box, change, copy, docked, file, folders, free, front, hold, inFolder, keep, layers, linked, load, lock, newFolder, open, pick, picked, plugin, put, redo, remove, scenesNow, show, take, title, undo, watchAll } from "./store.svelte.js";
  let { place, on } = $props();
  let wide = $derived(innerWidth.current ?? 1440); // the sides' widths, dragged
  // One column beside the picture, the list over what is set: the picture has the whole rest.
  const side = sized("overlays.side", 300, 268, () => Math.min(480, wide - 640));
  const list = sized("overlays.rows", 300, 130, () => (innerHeight.current ?? 778) - 300);
  let v = $derived(L.v), gone = $derived(v?.gone), all = $derived(layers()), leaving = $state.raw(null), naming = $state(null), files = $state();

  // Nothing runs, or only a stream that is still waited for: the overlays alone then. A session
  // that is there is looked at as it is.
  $effect(() => { L.stands; if (on && !L.v) need("overlays").catch(fail); });
  onMount(() => { const often = setInterval(() => on && watchAll(), 4000); return () => { clearInterval(often); if (L.v?.kind === "overlays") leave(); }; });
  let session = $derived(v && !gone ? v.session : null);
  $effect(() => { if (session && on) untrack(load); });
  $effect(() => { L.v?.editing; take(); });
  let names = $derived(JSON.stringify(v?.obs.scenes ?? []));
  $effect(() => { const all = JSON.parse(names); if (O.d) untrack(() => { scenesNow(all, v?.state.scene); watchAll(); }); });
  // While it is live or recorded, the scene that is on is seen as viewers see it: through OBS
  // Virtual Camera, started once. Stopped in OBS, it stays off.
  let asked = null;
  $effect(() => {
    if (!on || !v || v.obs.camera || !linked() || asked === v.session || L.filmed === v.session) return;
    // In studio mode what viewers see is beside what is edited.
    if (!v.obs.studio && (!v.begun || v.state.ended || O.scene !== v.state.scene || !O.view.pictures)) return;
    asked = v.session; order("camera");
  });
  $effect(() => { if (on) { O.picks; untrack(watchAll); } });

  // Where a link leads: overlays/<scene>/<layer>; else the scene that is on.
  let led = null, want = $state.raw(null);
  $effect(() => {
    if (!v || !O.d || led === place) return;
    const [scene, layer] = read(place).rest, names = v.obs.scenes;
    led = place;
    untrack(() => {
      const main = v.state.scene ?? v.scenes.main;
      open(scene && names.includes(scene) ? scene : scene || !names.length ? ALL : names.includes(O.scene) && O.scene !== ALL ? O.scene : names.includes(main) ? main : names[0]);
      want = layer ?? null; watchAll();
    });
  });
  $effect(() => { if (!want) return; const l = all.find(l => l.overlay === want || l.name === want); if (l) { pick(l.key); want = null; } });
  // Without OBS all the overlays, and once it is there the scene that is on.
  let without = false;
  $effect(() => {
    if (!v || !O.d) return;
    const names = v.obs.scenes, on = v.state.scene ?? v.scenes.main;
    untrack(() => {
      if (!names.length) { without = true; if (O.scene !== ALL) open(ALL); }
      else if (without) { without = false; open(names.includes(on) ? on : names[0]); watchAll(); }
    });
  });

  const tell = (id, op, more) => document.querySelector(`.overlays iframe[src*="/overlay/${id}?demo"]:not([src*="nodock"])`)?.contentWindow?.postMessage({ aftercast: op, ...more }, "*");

  const KINDS = [["Camera", "cam", /^(dshow_input|av_capture_input|v4l2_input)/], ["Screen", "screen", /^(monitor_capture|display_capture|screen_capture|xshm_input|pipewire-desktop)/], ["A window", "window", /^(window_capture|xcomposite_input)/, "Window"], ["A web page", "globe", /^browser_source/, "Web page"], ["Text", "text", /^text_/], ["Picture", "pic", /^image_source/], ["Video file", "film", /^ffmpeg_source/], ["Colour", "drop", /^color_source/], ["Microphone", "mic", /^(wasapi|pulse|coreaudio)_input/], ["Computer sound", "vol", /^(wasapi|pulse|coreaudio)_output/]];
  let picking = null;
  function make([name, , kind, called = name]) {
    const real = O.kinds.filter(k => kind.test(k)).sort().at(-1), n = free(called), [w, h] = O.canvas;
    if (name === "Picture" || name === "Video file") { picking = { real, name }; files.accept = name === "Picture" ? "image/*" : "video/*,audio/*"; files.value = ""; files.click(); return; }
    add(real, n, name === "Text" ? { text: "Your text" } : name === "A web page" ? { url: "https://", width: Math.round(w), height: Math.round(h) } : {});
  }
  async function chosen(e) {
    try { const [path] = await pathsOf(e.target.files); if (path) add(picking.real, free(path.split(/[\\/]/).at(-1).replace(/\.\w+$/, "")), picking.name === "Picture" ? { file: path } : { local_file: path, looping: true }); } catch (x) { fail(x); }
  }
  function adding(e, under) {
    if (O.scene === ALL) return menu(e, [...(v.obs.scenes.length ? ["Add to a scene", ...v.obs.scenes.map(s => [s, () => { open(s); watchAll(); }])] : []), [`Get more overlays`, () => go("addons"), { icon: "plus" }]], { under });
    const here = all.map(l => l.overlay), more = O.d.order.filter(id => plugin(id) && !here.includes(id)), scenes = v.obs.scenes.filter(s => s !== O.scene);
    menu(e, [`Add to ${O.scene}`, ...KINDS.filter(k => O.kinds.some(x => k[2].test(x))).map(k => [k[0], () => make(k), { icon: k[1] }]),
      ...(more.length ? [null, "One of your overlays", ...more.map(id => [title(id), () => addOverlay(id), { icon: "globe" }])] : []),
      ...(scenes.length ? [null, "Another scene in it", ...scenes.map(s => [s, () => add("scene", s), { icon: "layers" }])] : []), null, [picked().length ? "A folder with the chosen ones" : "A folder", () => (naming = newFolder(picked())), { icon: "folderplus" }], ["Get more looks and overlays", () => go("addons"), { icon: "plus" }]], { under });
  }
  const taking = () => { const list = picked().filter(l => l.item); if (list.length) leaving = list; };
  function onmenu(e, l) {
    const list = picked();
    if (!l) return menu(e, [["Add something", () => adding(e)], ["Choose all", () => (O.picks = all.filter(l => !l.locked).map(l => l.key)), { key: "Ctrl A" }]]);
    const many = list.length > 1, them = many ? "them" : "it", id = l.overlay, missing = id && linked() ? v.obs.scenes.filter(s => !v.obs.items.some(i => i.scene === s && i.overlay === id)) : [];
    menu(e, [[l.on ? `Hide ${them}` : `Show ${them}`, () => show(list, !l.on), { key: "H" }], l.item && [l.locked ? `Unlock ${them}` : `Lock ${them}`, () => lock(list, !l.locked), { key: "L" }],
      !many && missing.length && O.scene !== ALL && ["Put on every scene", async () => { for (const s of missing) await addOverlay(id, s); }], null,
      !id && !many && ["Rename", () => (naming = l.key), { key: "F2" }], list.some(l => !l.overlay) && ["Make a copy", () => copy(list), { key: "Ctrl D" }],
      ["Put in a folder", () => { const all = folders().list; if (!all.length) naming = newFolder(list); else menu(e, ["Which folder", ...all.map(f => [f.name, () => file(list, f.id)]), null, ["A new one", () => (naming = newFolder(list))]]); }], inFolder(l) && ["Take out of its folder", () => file(list, null)], null,
      ["To the front", () => front(list)], ["To the back", () => behind(list)], l.item && null, l.item && [`Take ${them} out`, taking, { bad: true, key: "Del" }]].filter(x => x !== false && x !== undefined && x !== 0 && x !== ""));
  }

  let nudged = null, rest = 0;
  function keys(e) {
    if (!on || !O.d || e.target.closest?.("input, textarea, dialog, .menu")) return;
    const list = picked(), k = e.key.toLowerCase(), by = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] }[k];
    if (by && list.length && !e.altKey && !e.ctrlKey) { // a run of presses is one step back
      const free = list.filter(l => !l.locked && !docked(l)), n = e.shiftKey ? 10 : 1;
      nudged ??= hold(free);
      for (const l of free) { const b = box(l); put(l, { ...b, cx: b.cx + by[0] * n, cy: b.cy + by[1] * n }); }
      clearTimeout(rest); rest = setTimeout(() => { keep(nudged); nudged = null; }, 600);
    } else if (e.ctrlKey && k === "z") e.shiftKey ? redo() : undo();
    else if (e.ctrlKey && k === "y") redo();
    else if (e.ctrlKey && k === "d") copy(list);
    else if (e.ctrlKey && k === "a") O.picks = all.filter(l => !l.locked).map(l => l.key);
    else if (e.ctrlKey || e.altKey || !list.length) return;
    else if (k === "h") show(list, !list.every(l => l.on));
    else if (k === "l") lock(list, !list.every(l => l.locked));
    else if (k === "delete" || k === "backspace") taking();
    else if (k === "f2" && list.length === 1 && !list[0].overlay) naming = list[0].key;
    else if (k === "escape") pick(null);
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={keys} />
<input type="file" class="sr" tabindex="-1" aria-hidden="true" bind:this={files} onchange={chosen}>

{#if v && !gone && O.d}
  <div class="overlays" style:--side="{side.now}px" style:--list="{list.now}px">
    <div class="mid"><Tools {all} onremove={taking} /><Picture {all} {on} {onmenu} /><Dock {on} /></div>
    <div class="side"><Layers {all} {onmenu} onadd={adding} bind:naming />
      <Edge size={list} flat label="The list's height" style="left: 8px; right: 8px; top: {list.now - 3}px" />
      <Inspect {all} onremove={taking} {tell} /></div>
    <Edge size={side} way={-1} label="The width of the side" style="right: {side.now + 5}px; top: 8px; bottom: 8px" />
  </div>
{:else if gone}
  <div class="alone"><h1>It has ended</h1><p>What it left is in its own tab.</p><button class="btn big next" onclick={() => start("overlays")}><Icon name="layers" size={18} />Edit the overlays</button></div>
{:else if L.stands.failed && L.kind === "overlays"}
  <div class="alone"><h1>It could not open</h1><p>{L.stands.failed}</p><button class="btn big next" onclick={() => start("overlays")}><Icon name="redo" size={18} />Try again</button></div>
{:else}<div class="alone"><span class="wait"><Ring size={64} /></span><p>Getting your overlays</p></div>{/if}

{#if leaving}
  <Dialog width={460} label="Take it out" close={() => (leaving = null)} plain>
    <div class="sure"><h2>Take {leaving.length > 1 ? `these ${leaving.length}` : leaving[0].name} out of {O.scene}?</h2><p>{leaving.length > 1 ? "They leave" : "It leaves"} this scene in OBS too. This cannot be undone here.</p>
      <div><button class="btn" onclick={() => (leaving = null)}>Leave {leaving.length > 1 ? "them" : "it"} in</button><button class="btn stop" onclick={() => { remove(leaving); leaving = null; }}><Icon name="trash" size={17} />Take {leaving.length > 1 ? "them" : "it"} out</button></div></div>
  </Dialog>
{/if}

<style>
  .overlays { position: relative; height: 100%; display: grid; grid-template-columns: minmax(0, 1fr) var(--side); gap: 8px; padding: 8px; } .side { position: relative; min-height: 0; display: grid; grid-template-rows: var(--list) minmax(0, 1fr); gap: 8px; } .mid { display: flex; flex-direction: column; min-width: 0; min-height: 0; gap: 8px; }
  .alone { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; text-align: center; padding: 40px; } .alone h1 { font-size: 44px; font-weight: 800; } .alone p { color: var(--dim); font-size: 17px; max-width: 520px; margin-bottom: 18px; user-select: text; overflow-wrap: anywhere; }
  .wait { color: var(--raised); animation: turn 1.6s linear infinite; } @keyframes turn { to { transform: rotate(360deg); } }
  .sure { padding: 28px 28px 22px; } .sure h2 { font-size: 24px; overflow-wrap: anywhere; } .sure p { color: var(--dim); margin: 8px 0 24px; } .sure div { display: flex; justify-content: flex-end; gap: 8px; }
</style>
