<script>
  // The tab of the overlays: what is on the picture of each scene, changed where it is. It needs
  // OBS and the overlays running, so it starts them when no stream, recording or rehearsal does.
  import { onMount, untrack } from "svelte";
  import { fail, go } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import { pathsOf } from "../lib/api.js";
  import { L, leave, start, tell as order, want as need } from "../live/live.svelte.js";
  import { lookScreens, pictureMenu } from "../live/picture.js";
  import Dialog from "../ui/Dialog.svelte";
  import { can, keyOf, onKey } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { innerWidth } from "svelte/reactivity/window";
  import { sized } from "../ui/sized.svelte.js";
  import Edge from "../ui/Edge.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Ring from "../ui/Ring.svelte";
  import Dock from "./Dock.svelte";
  import Inspect from "./Inspect.svelte";
  import Layers from "./Layers.svelte";
  import Picture from "./Picture.svelte";
  import SceneStrip from "./SceneStrip.svelte";
  import Studio from "./Studio.svelte";
  import Tools from "./Tools.svelte";
  import { ALL, O, add, addOverlay, behind, box, clipOf, copy, docked, file, folders, free, front, heard, hold, icon, inFolder, keep, layers, linked, load, lock, newFolder, open, paste, pick, picked, plugin, put, redo, remove, scenesNow, see, show, take, title, undo, watchAll } from "./store.svelte.js";
  let { place, on } = $props();
  let wide = $derived(innerWidth.current ?? 1440); // the sides' widths, dragged
  // The list at the left, what is set at the right, no wider at first than they need: the
  // picture is as wide as the room between them, and so as high as it can be.
  const most = () => Math.min(460, (wide - 520) / 2);
  const list = sized("overlays.list", 240, 200, most), side = sized("overlays.side", 268, 268, most);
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
  // Told again when studio mode goes on: OBS runs the scene that is got ready only then.
  $effect(() => { if (on) { O.picks; v?.obs.studio; untrack(watchAll); } });
  $effect(() => { if (on && linked()) untrack(lookScreens); });
  $effect(() => { O.scene; untrack(() => (O.zoom = 1)); });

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
  const kinds = $derived(KINDS.filter(k => O.kinds.some(x => k[2].test(x)))), missing = $derived(O.d && v?.obs.scenes.length && O.scene !== ALL ? O.d.order.filter(id => plugin(id) && !all.some(l => l.overlay === id)) : []);
  let puts = $derived(O.scene === ALL || !linked() ? [] : [...missing.map(id => ({ name: title(id), icon: icon(id), run: () => addOverlay(id) })), ...kinds.map(k => ({ name: k[0], icon: k[1], run: () => make(k) }))]);
  function addable() {
    if (O.scene === ALL) return [...(v.obs.scenes.length ? ["Add to a scene", ...v.obs.scenes.map(s => [s, () => open(s), { icon: "screen" }])] : []), ["Get more overlays", () => go("addons"), { icon: "plus" }]];
    const scenes = v.obs.scenes.filter(s => s !== O.scene), put = p => [p.name, p.run, { icon: p.icon }];
    return [`Add to ${O.scene}`, ...puts.slice(missing.length).map(put), ...(missing.length ? [null, "One of your overlays", ...puts.slice(0, missing.length).map(put)] : []),
      ...(scenes.length ? [null, "Another scene in it", ...scenes.map(s => [s, () => add("scene", s), { icon: "layers" }])] : []), null, [picked().length ? "A folder with the chosen ones" : "A folder", () => (naming = newFolder(picked())), { icon: "folderplus" }], ["Get more looks and overlays", () => go("addons"), { icon: "plus" }]];
  }
  const adding = (e, under) => menu(e, addable(), { under });
  const taking = () => { const list = picked().filter(l => l.item); if (list.length) leaving = list; };
  const everything = () => (O.picks = all.filter(l => !l.locked).map(l => l.key));
  const pasting = () => (O.clip.length && O.scene !== ALL ? [[O.clip.length > 1 ? `Paste ${O.clip.length}` : `Paste ${O.clip[0].name}`, paste, { icon: "board", key: keyOf("paste") }]] : []);
  // Twice on something opens it: the status bar shows what is in it, anything else its settings.
  function twice(l) {
    pick(l.key);
    if (l.overlay === "status") see({ barOpen: !O.view.barOpen });
    O.part = l.overlay && !plugin(l.overlay).params.length && l.overlay !== "status" ? "look" : "set";
  }
  // On the list where nothing is.
  function onempty(e) {
    const some = all.length > 0, free = all.filter(l => l.item);
    menu(e, [["Add something", addable(), { icon: "plus" }], ...pasting(), ["New folder", () => (naming = newFolder([])), { icon: "folderplus" }],
      ...(some ? [null, ["Choose all", everything, { icon: "check", key: keyOf("choose-all") }], ["Show all", () => show(all, true), { icon: "eye" }], ["Hide all", () => show(all, false), { icon: "eyeoff" }]] : []),
      ...(free.length ? [["Lock all", () => lock(free, true), { icon: "lock" }], ["Unlock all", () => lock(free, false), { icon: "unlock" }]] : [])]);
  }
  // On the picture where nothing is.
  const onpaper = e => menu(e, [["Add something", addable(), { icon: "plus" }], ...pasting(), ["Choose all", everything, { icon: "check", key: keyOf("choose-all") }],
    ...(linked() && O.scene !== ALL && O.scene !== v.scenes.privacy ? [null, ...pictureMenu(O.scene, { viewers: true })] : []), null,
    ["How close", [["All of it", () => (O.zoom = 1), { on: O.zoom === 1, key: keyOf("see-whole") }], ...[1.5, 2, 4].map(n => [`${n * 100}%`, () => (O.zoom = n), { on: O.zoom === n }]), null, ["Ctrl and the wheel does it too", () => {}]], { icon: "search" }],
    [O.view.still ? "Unlock the picture" : "Lock the picture", () => see({ still: !O.view.still }), { icon: O.view.still ? "unlock" : "lock" }]]);
  function onmenu(e, l) {
    const list = picked();
    if (!l) return onpaper(e);
    const many = list.length > 1, them = many ? "them" : "it", id = l.overlay, missing = id && linked() ? v.obs.scenes.filter(s => !v.obs.items.some(i => i.scene === s && i.overlay === id)) : [];
    const into = [...folders().list.map(f => [f.name, () => file(list, f.id), { icon: "folder" }]), ...(folders().list.length ? [null] : []), ["A new one", () => (naming = newFolder(list)), { icon: "folderplus" }]];
    menu(e, [!many && ["Settings", () => { twice(l); }, { icon: "gear", key: "Double click" }], !many && !id && ["Filters", () => (O.part = "filters"), { icon: "spark" }], !many && null,
      [l.on ? `Hide ${them}` : `Show ${them}`, () => show(list, !l.on), { icon: l.on ? "eyeoff" : "eye", key: keyOf("layer-hide") }], l.item && [l.locked ? `Unlock ${them}` : `Lock ${them}`, () => lock(list, !l.locked), { icon: l.locked ? "unlock" : "lock", key: keyOf("layer-lock") }],
      !id && !many && ["Rename", () => (naming = l.key), { icon: "note", key: keyOf("layer-name") }], null,
      l.item && ["Copy", () => clipOf(list), { icon: "copy", key: keyOf("copy") }], ...pasting(), list.some(l => !l.overlay) && ["Make a copy here", () => copy(list), { icon: "copy", key: keyOf("duplicate") }],
      !many && missing.length && O.scene !== ALL && ["Put on every scene", async () => { for (const s of missing) await addOverlay(id, s); }, { icon: "screen" }], null,
      ["Order", [["To the front", () => front(list), { icon: "front" }], ["To the back", () => behind(list), { icon: "layers" }]], { icon: "layers" }], ["Folder", [...into, ...(inFolder(l) ? [null, ["Take out of its folder", () => file(list, null), { icon: "out" }]] : [])], { icon: "folder" }],
      ...(!many && !id && !heard(l.item.kind) ? [null, ...pictureMenu(l.item.source)] : []),
      l.item && null, l.item && [`Take ${them} out`, taking, { icon: "trash", bad: true, key: keyOf("layer-remove") }]].filter(x => x !== false && x !== undefined && x !== 0 && x !== ""));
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
    } else if (!onKey(e, ["overlays"])) return;
    e.preventDefault();
  }
  const some = () => !!O.d && picked().length > 0;
  onMount(() => can("overlays", {
    undo, redo, duplicate: [() => copy(picked()), some], copy: [() => clipOf(picked()), some], paste: [paste, () => O.clip.length], "see-whole": () => (O.zoom = 1), "choose-all": everything,
    "layer-hide": [() => show(picked(), !picked().every(l => l.on)), some], "layer-lock": [() => lock(picked(), !picked().every(l => l.locked)), some], "layer-remove": [taking, some],
    "layer-name": [() => (naming = picked()[0].key), () => some() && picked().length === 1 && !picked()[0].overlay], "let-go": [() => pick(null), some],
  }));
</script>

<svelte:window onkeydown={keys} />
<input type="file" class="sr" tabindex="-1" aria-hidden="true" bind:this={files} onchange={chosen}>

{#if v && !gone && O.d}
  <div class="overlays" style:--side="{side.now}px" style:--list="{list.now}px">
    <div class="left"><Layers {all} {onmenu} {onempty} ontwice={twice} onadd={adding} bind:naming />{#if linked() && v.obs.studio}<Studio {on} />{/if}</div>
    <div class="mid"><Tools {all} onremove={taking} /><Picture {all} {on} {onmenu} ontwice={twice} /><SceneStrip {on} /><Dock {on} /></div>
    <Inspect {all} {puts} onremove={taking} {tell} />
    <Edge size={list} label="The list's width" style="left: {list.now + 5}px; top: 8px; bottom: 8px" />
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
  .overlays { position: relative; height: 100%; display: grid; grid: minmax(0, 1fr) / var(--list) minmax(0, 1fr) var(--side); gap: 8px; padding: 8px; } .left, .mid { display: flex; flex-direction: column; min-width: 0; min-height: 0; gap: 8px; }
  .alone { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; text-align: center; padding: 40px; } .alone h1 { font-size: 44px; font-weight: 800; } .alone p { color: var(--dim); font-size: 17px; max-width: 520px; margin-bottom: 18px; user-select: text; overflow-wrap: anywhere; }
  .wait { color: var(--raised); animation: turn 1.6s linear infinite; } @keyframes turn { to { transform: rotate(360deg); } }
  .sure { padding: 28px 28px 22px; } .sure h2 { font-size: 24px; overflow-wrap: anywhere; } .sure p { color: var(--dim); margin: 8px 0 24px; } .sure div { display: flex; justify-content: flex-end; gap: 8px; }
</style>
