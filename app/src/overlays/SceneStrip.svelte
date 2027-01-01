<script>
  // All the scenes, as small pictures under the big one: press one to edit it, twice to put it on,
  // drag it to another place, and make, copy, name and delete them. OBS has each change at once.
  import { onMount } from "svelte";
  import ScenePic from "../live/ScenePic.svelte";
  import { L, tell, turns, watch } from "../live/live.svelte.js";
  import { say } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { pictureMenu } from "../live/picture.js";
  import Rename from "../ui/Rename.svelte";
  import { ALL, O, awaitScene, free, open } from "./store.svelte.js";

  let { on } = $props();
  const ROLES = { main: "Your main scene", brb: "Break", privacy: "Hides your screen", starting: "Before you start", ending: "The end" };
  let v = $derived(L.v), scenes = $derived(v?.obs.scenes ?? []), airing = $derived(!!v?.begun && !v.state.ended);
  const roles = s => Object.keys(ROLES).filter(r => v.scenes[r] === s);
  let box = $state(), naming = $state(null), dragged = $state(null), over = $state(null);
  let going = $state(null), instead = $state(null); // the scene to delete, and which takes its place

  onMount(() => watch(turns(() => (on ? scenes.filter(s => s !== v.scenes.privacy) : []))));
  const putOn = s => s !== v.state.scene && tell("scene", { name: s });
  // The edited one is in sight, also when it was chosen somewhere else.
  $effect(() => { O.scene; scenes.length; box?.querySelector(".one.on")?.scrollIntoView({ block: "nearest", inline: "nearest" }); });

  const edit = e => tell("edit_scene", { edit: e });
  const taken = name => (free(name) === name ? false : (say(`Something in OBS is called ${name} already`), true));
  function make(name) { naming = null; if (!name || taken(name)) return; awaitScene(name); edit({ do: "new", name }); }
  function rename(s, name) { naming = null; if (name && !taken(name)) edit({ do: "rename", scene: s, name }); }
  function copy(s) { const name = free(s); awaitScene(name); edit({ do: "copy", scene: s, name }); }
  function ask(s) {
    if (airing && s === v.state.scene) return say("It is on now. Put another scene on first");
    going = s; instead = null;
  }
  function remove() { edit({ do: "remove", scene: going, instead }); going = null; }
  function order(names) { L.v = { ...L.v, obs: { ...L.v.obs, scenes: names } }; tell("order_scenes", { scenes: names }); }
  function move(s, to) { const names = scenes.filter(x => x !== s); names.splice(to, 0, s); order(names); }
  function drop(e, s) { e.preventDefault(); const d = dragged; dragged = over = null; if (d && d !== s) { const at = scenes.indexOf(s); move(d, at); } }
  const more = (e, s) => { const i = scenes.indexOf(s); menu(e, [
    s !== v.state.scene && [airing ? "Put it on" : "Switch OBS to it", () => putOn(s), { icon: "live", key: "Double click" }],
    ["Rename", () => (naming = s), { icon: "note", key: "F2" }], ["Make a copy", () => copy(s), { icon: "copy" }],
    i > 0 && ["Move left", () => move(s, i - 1), { icon: "left" }], i < scenes.length - 1 && ["Move right", () => move(s, i + 1), { icon: "right" }],
    ...(s === v.scenes.privacy ? [] : [null, ...pictureMenu(s)]),
    scenes.length > 1 && null, scenes.length > 1 && ["Delete", () => ask(s), { bad: true, icon: "trash", key: "Del" }]].filter(x => x !== false)); };
  function keys(e, s) {
    if (e.target.closest("input")) return;
    const all = [...box.querySelectorAll(".one")], i = scenes.indexOf(s), to = { ArrowRight: i + 1, ArrowLeft: i - 1 }[e.key];
    if (to != null) all[to]?.focus(); else if (e.key === "F2") naming = s; else if (e.key === "Delete" && scenes.length > 1) ask(s); else return;
    e.preventDefault(); e.stopPropagation();
  }
  // The wheel goes along them.
  const wheel = e => { if (!e.ctrlKey && box.scrollWidth > box.clientWidth) { box.scrollLeft += e.deltaY + e.deltaX; e.preventDefault(); } };
  const empty = e => menu(e, [["New scene", () => (naming = ALL), { icon: "plus" }], ["All overlays", () => open(ALL), { icon: "layers" }]]);
</script>

{#if scenes.length}
  <div class="strip" role="presentation" oncontextmenu={empty}>
    <div class="all" bind:this={box} role="radiogroup" tabindex="-1" aria-label="The scene that is edited" {@attach el => { el.addEventListener("wheel", wheel, { passive: false }); return () => el.removeEventListener("wheel", wheel); }}>
      {#each scenes as s (s)}{@const shown = s === v.state.scene}
        <div class="one" class:on={s === O.scene} class:over={over === s && dragged !== s} class:under={scenes.indexOf(dragged) < scenes.indexOf(s)} role="radio" tabindex="0" aria-checked={s === O.scene} draggable={naming !== s} title="{s}{roles(s).length ? `. ${roles(s).map(r => ROLES[r]).join(", ")}` : ""}{shown ? `. ${airing ? "Viewers see it" : "On in OBS"}` : ". Double click puts it on"}"
          onclick={() => naming === s || open(s)} ondblclick={() => naming === s || putOn(s)} onkeydown={e => { if (e.target === e.currentTarget && [" ", "Enter"].includes(e.key)) { open(s); e.preventDefault(); } else keys(e, s); }} oncontextmenu={e => more(e, s)}
          ondragstart={e => { dragged = s; e.dataTransfer.effectAllowed = "move"; }} ondragend={() => (dragged = over = null)} ondragover={e => { if (dragged) { e.preventDefault(); over = s; } }} ondrop={e => drop(e, s)}>
          <i><ScenePic scene={s} /></i>
          {#if naming === s}<Rename value={s} done={n => rename(s, n)} />{:else}<b>{#if shown}<u class:live={airing}></u>{/if}<span>{s}</span></b>{/if}
        </div>
      {/each}
      {#if naming === ALL}<div class="one new" {@attach el => el.scrollIntoView()}><i><Icon name="plus" size={20} /></i><Rename value="" done={make} /></div>{/if}
    </div>
    <div class="more"><button title="Make an empty scene" onclick={() => (naming = ALL)}><Icon name="plus" size={16} />New</button><button class:on={O.scene === ALL} aria-pressed={O.scene === ALL} title="Every overlay there is, in no scene" onclick={() => open(ALL)}><Icon name="layers" size={16} />All</button></div>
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
  .strip { flex: none; display: flex; gap: 8px; height: 86px; container-type: inline-size; }
  .all { flex: 1; min-width: 0; display: flex; gap: 6px; overflow: auto hidden; scrollbar-width: none; padding: 3px; }
  .one { position: relative; flex: 1 1 0; min-width: 94px; max-width: 132px; height: 80px; display: flex; flex-direction: column; gap: 4px; cursor: pointer; color: var(--dim); border-radius: 13px; outline-offset: 1px; } .one:hover { color: var(--text); }
  i { position: relative; flex: 1; min-height: 0; border-radius: 13px; overflow: hidden; background: var(--panel); color: var(--faint); display: grid; place-items: center; transition: background .12s; } .one:hover i { background: var(--raised); }
  .one.on { color: var(--text); } .one.on i { box-shadow: 0 0 0 3px var(--marigold); }
  b { height: 18px; display: flex; align-items: center; justify-content: center; gap: 6px; font-weight: 600; font-size: 13px; } span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } u { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--moss); } .live { background: var(--red); }
  .one :global(input) { height: 18px; margin: 0; font-size: 13px; font-weight: 600; text-align: center; }
  .over::before { content: ""; position: absolute; left: -5px; top: 4px; bottom: 22px; width: 3px; border-radius: 2px; background: var(--marigold); } .over.under::before { left: auto; right: -5px; }
  .more { flex: none; display: grid; gap: 6px; padding: 3px 0; } .more button { min-width: 74px; padding: 0 14px 0 11px; border-radius: 13px; background: var(--panel); color: var(--dim); display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 13.5px; } .more button:hover { background: var(--raised); color: var(--text); } .more .on, .more .on:hover { box-shadow: 0 0 0 3px var(--marigold); color: var(--text); }
  /* In a low window their names are enough: the picture needs the room. */
  @media (max-height: 690px) { .strip { height: 40px; } .one { height: 34px; max-width: none; flex: 0 0 auto; min-width: 0; justify-content: center; padding: 0 14px; background: var(--panel); } .one i { display: none; } .one.on { box-shadow: 0 0 0 3px var(--marigold); } .over::before { bottom: 4px; } .more { grid-auto-flow: column; } .new { min-width: 130px; } }
  .sure { padding: 28px 28px 22px; } .sure h2 { font-size: 24px; white-space: normal; overflow-wrap: anywhere; } .sure p { color: var(--dim); margin: 8px 0 20px; } .takes { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 8px 8px 8px 16px; margin-bottom: 22px; border-radius: 14px; background: var(--raised); } .takes span { font-weight: 500; } .do { display: flex; justify-content: flex-end; gap: 8px; }
</style>
