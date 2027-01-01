<script>
  // The scene that is edited, and under its name all of them: choose one, drag it to another
  // place in the list, make, copy, name and delete them. OBS has each change at once.
  import { tick } from "svelte";
  import ScenePic from "../live/ScenePic.svelte";
  import { L, tell, turns, watch } from "../live/live.svelte.js";
  import { say } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Rename from "../ui/Rename.svelte";
  import { ALL, O, awaitScene, free, open } from "./store.svelte.js";

  const ROLES = { main: "Your main scene", brb: "Break", privacy: "Hides your screen", starting: "Before you start", ending: "The end" };
  let v = $derived(L.v), scenes = $derived(v?.obs.scenes ?? []), airing = $derived(!!v?.begun && !v.state.ended);
  const SETS = "\0sets"; // the name of a new collection is written
  const roles = s => Object.keys(ROLES).filter(r => v.scenes[r] === s);
  let me = $state(), box = $state(), shows = $state(false), naming = $state(null), dragged = $state(null), over = $state(null);
  let going = $state(null), instead = $state(null); // the scene to delete, and which takes its place

  $effect(() => { // the pictures, while the list is open
    if (!shows) return;
    return watch(turns(() => scenes.filter(s => s !== v.scenes.privacy)));
  });
  async function toggle() {
    if (shows) return shut();
    shows = true; naming = null; await tick();
    const r = me.getBoundingClientRect();
    box.showPopover(); box.style.left = Math.max(8, Math.min(r.left - 2, innerWidth - box.offsetWidth - 8)) + "px"; box.style.top = r.bottom + 8 + "px"; box.style.maxHeight = innerHeight - r.bottom - 24 + "px";
    (box.querySelector("button.on") ?? box.querySelector("button"))?.focus({ preventScroll: true });
  }
  const shut = () => { shows = false; naming = null; me?.focus({ preventScroll: true }); };
  const away = e => { if (shows && !e.target.closest(".scenes, .menu, dialog") && !me.contains(e.target)) shows = false; };
  const choose = s => { open(s); shut(); };

  const edit = e => tell("edit_scene", { edit: e });
  const taken = name => (free(name) === name ? false : (say(`Something in OBS is called ${name} already`), true));
  function make(name) { naming = null; if (!name || taken(name)) return; awaitScene(name); edit({ do: "new", name }); shut(); }
  function rename(s, name) { naming = null; if (name && !taken(name)) edit({ do: "rename", scene: s, name }); }
  function copy(s) { const name = free(s); awaitScene(name); edit({ do: "copy", scene: s, name }); shut(); }
  function ask(s) {
    if (airing && s === v.state.scene) return say("It is on now. Put another scene on first");
    going = s; instead = null; shows = false;
  }
  function remove() { edit({ do: "remove", scene: going, instead }); going = null; }
  function order(names) { L.v = { ...L.v, obs: { ...L.v.obs, scenes: names } }; tell("order_scenes", { scenes: names }); }
  function move(s, to) { const names = scenes.filter(x => x !== s); names.splice(to, 0, s); order(names); }
  function drop(e, s) { e.preventDefault(); const d = dragged; dragged = over = null; if (d && d !== s) { const at = scenes.indexOf(s); move(d, at); } }
  const more = (e, s) => { const i = scenes.indexOf(s); menu(e, [
    s !== v.state.scene && [airing ? "Put it on" : "Switch OBS to it", () => tell("scene", { name: s }), { icon: "live" }],
    ["Rename", () => (naming = s), { icon: "note" }], ["Make a copy", () => copy(s), { icon: "copy" }],
    i > 0 && ["Move up", () => move(s, i - 1), { icon: "up" }], i < scenes.length - 1 && ["Move down", () => move(s, i + 1), { icon: "down" }],
    scenes.length > 1 && null, scenes.length > 1 && ["Delete", () => ask(s), { bad: true, icon: "trash" }]].filter(x => x !== false)); };
  // Each collection of OBS has scenes of its own.
  let sets = $derived(v?.obs.collections ?? { all: [] }), live = $derived(airing && v.kind !== "overlays");
  const collections = e => menu(e, ["Scene collections", ...sets.all.map(c => [c, () => c === sets.current || tell("collection", { name: c }), { icon: c === sets.current ? "check" : "folder" }]), null, ["New collection", () => (naming = SETS), { icon: "plus" }]], { under: e.currentTarget });
  function collect(name) { naming = null; if (!name) return; if (sets.all.includes(name)) return say(`There is a collection ${name} already`); tell("collection", { name, new: true }); shut(); }
  function keys(e) {
    if (e.target.closest("input")) return;
    const all = [...box.querySelectorAll(".who, .foot button")], i = all.indexOf(document.activeElement), s = document.activeElement?.dataset?.scene;
    if (e.key === "ArrowDown") all[(i + 1) % all.length].focus(); else if (e.key === "ArrowUp") all[(i - 1 + all.length) % all.length].focus();
    else if (e.key === "Escape") shut(); else if (e.key === "F2" && s) naming = s; else if (e.key === "Delete" && s && scenes.length > 1) ask(s); else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>

<svelte:window onpointerdown={away} onresize={() => (shows = false)} />
<button class="scene" bind:this={me} title={O.scene || "The scenes"} aria-haspopup="dialog" aria-expanded={shows} onclick={toggle}><h2>{O.scene || "All overlays"}</h2><Icon name="down" size={16} /></button>

{#if shows}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scenes" popover="manual" role="dialog" aria-label="The scenes" tabindex="-1" bind:this={box} onkeydown={keys}>
    <div class="all">
      {#each scenes as s (s)}{@const on = s === v.state.scene}
        <div class="one" class:on={s === O.scene} class:over={over === s && dragged !== s} class:under={scenes.indexOf(dragged) < scenes.indexOf(s)} role="presentation" draggable={naming !== s} oncontextmenu={e => more(e, s)}
          ondragstart={e => { dragged = s; e.dataTransfer.effectAllowed = "move"; }} ondragend={() => (dragged = over = null)} ondragover={e => { if (dragged) { e.preventDefault(); over = s; } }} ondrop={e => drop(e, s)}>
          <button class="who" class:on={s === O.scene} data-scene={s} title={s} onclick={() => naming === s || choose(s)}>
            <i><ScenePic scene={s} /></i>
            <span>{#if naming === s}<Rename value={s} done={n => rename(s, n)} />{:else}<b>{s}</b>{/if}{#if on || roles(s).length}<small class:live={on && airing}>{on ? (airing ? "Viewers see it" : "On in OBS") : ROLES[roles(s)[0]]}</small>{/if}</span></button>
          <button class="tool" title="More" aria-label="More about {s}" onclick={e => more(e, s)}><Icon name="more" size={17} /></button>
        </div>
      {/each}
    </div>
    <div class="foot">
      {#if scenes.length}{#if naming === ALL}<div class="name"><Rename value="" done={make} /></div>{:else}<button onclick={() => (naming = ALL)}><Icon name="plus" size={17} />New scene</button>{/if}{/if}
      <button class:on={O.scene === ALL} onclick={() => choose(ALL)}><Icon name="layers" size={17} />All overlays</button>
      {#if sets.all.length}{#if naming === SETS}<div class="name"><Rename value="" done={collect} /></div>{:else}<button class="sets" disabled={live} title={live ? "Every scene changes with it: not while it is live" : "Each collection has scenes of its own"} onclick={collections}><Icon name="folder" size={17} /><b>{sets.current}</b><small>Collection</small><Icon name="right" size={15} /></button>{/if}{/if}
    </div>
  </div>
{/if}

{#if going}
  {@const uses = roles(going)}
  <Dialog width={460} label="Delete the scene" close={() => (going = null)} plain>
    <div class="sure"><h2>Delete {going}?</h2>
      <p>It goes from OBS too, with every place in it. This cannot be undone.</p>
      {#if uses.length}<div class="takes"><span>{uses.map(r => ROLES[r]).join(", ")}. Which scene does that now?</span><Choose label="Which takes its place" value={instead} options={[[null, "Choose"], ...scenes.filter(s => s !== going).map(s => [s, s])]} pick={s => (instead = s)} /></div>{/if}
      <div class="do"><button class="btn" onclick={() => (going = null)}>Keep it</button><button class="btn stop" disabled={uses.length > 0 && !instead} onclick={remove}><Icon name="trash" size={17} />Delete it</button></div></div>
  </Dialog>
{/if}

<style>
  .scene { flex: 1; min-width: 0; min-height: 0; height: 36px; display: flex; align-items: center; gap: 7px; padding: 0 10px; border-radius: 11px; text-align: left; } .scene:hover, .scene[aria-expanded="true"] { background: var(--raised); } .scene > :global(svg) { flex: none; color: var(--dim); } h2 { font-size: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .scenes { position: fixed; inset: auto; margin: 0; border: 0; padding: 8px; width: 316px; border-radius: 20px; background: var(--raised); color: var(--text); box-shadow: 0 18px 50px #0009; flex-direction: column; outline: none; } .scenes:popover-open { display: flex; }
  .all { overflow: auto; scrollbar-width: none; min-height: 0; } .one { position: relative; display: flex; align-items: center; height: 54px; border-radius: 14px; padding-right: 8px; } .one:hover, .one:focus-within { background: var(--hover); }
  .one.over::before { content: ""; position: absolute; left: 8px; right: 8px; top: -1px; height: 2px; border-radius: 1px; background: var(--marigold); }
  .one.over.under::before { top: auto; bottom: -1px; }
  .who { flex: 1; min-width: 0; min-height: 0; height: 100%; display: flex; align-items: center; gap: 12px; padding: 0 6px; text-align: left; outline-offset: -2px; border-radius: 14px; }
  i { position: relative; width: 74px; height: 42px; flex: none; border-radius: 9px; overflow: hidden; background: #101116; color: #8b8a88; display: grid; place-items: center; } .one.on i { box-shadow: 0 0 0 2px var(--marigold); }
  span { flex: 1; min-width: 0; display: grid; line-height: 1.25; } b { font-weight: 600; font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 12.5px; } .live { color: var(--red); font-weight: 600; }
  .tool { width: 32px; height: 32px; min-height: 0; opacity: 0; } .one:hover .tool, .one:focus-within .tool { opacity: 1; } .tool:hover { background: var(--raised); }
  .foot { flex: none; border-top: 1px solid var(--line); margin-top: 8px; padding-top: 8px; display: grid; } .foot button { height: 38px; min-height: 0; padding: 0 12px; border-radius: 11px; display: flex; align-items: center; gap: 12px; font-weight: 500; text-align: left; } .foot button:hover { background: var(--hover); } .foot button :global(svg) { color: var(--dim); } .foot .on { color: var(--marigold-text); font-weight: 600; } .name { padding: 6px 14px; } .sets b { flex: 1; } .sets:disabled { opacity: .5; }
  .sure { padding: 28px 28px 22px; } .sure h2 { font-size: 24px; white-space: normal; overflow-wrap: anywhere; } .sure p { color: var(--dim); margin: 8px 0 20px; } .takes { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 8px 8px 8px 16px; margin-bottom: 22px; border-radius: 14px; background: var(--raised); } .takes span { font-weight: 500; } .do { display: flex; justify-content: flex-end; gap: 8px; }
</style>
