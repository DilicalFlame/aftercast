<script>
  // What the viewers see, as OBS draws it: beside the rest, or loose over the page, where it
  // can be dragged and made bigger. Remembers where it was put.
  import { onMount } from "svelte";
  import Camera from "../overlays/Camera.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { pictureMenu } from "./picture.js";
  import { go } from "../shell/shell.svelte.js";
  import { editScene } from "../overlays/store.svelte.js";
  import { L, pics, watch } from "./live.svelte.js";
  let { word = "Live", plain = false, on = true, scene } = $props();
  let shown = $derived(scene ?? L.v?.state.scene ?? L.v?.scenes.main);
  let image = $derived(pics[shown] ?? ""), box = $state();
  // The scene that is on moves, through OBS Virtual Camera. Any other, or without the camera, is
  // one still after another. A rehearsal starts the camera: stopped in OBS, its picture stops too.
  let here = $derived(!!shown && shown === L.v?.state.scene), camera = $derived(on && here && L.v.obs.camera), moving = $state(false);
  let stopped = $derived(here && L.v.kind === "rehearse" && L.filmed === L.v.session && !L.v.obs.camera);
  const kept = () => { try { return JSON.parse(localStorage.monitor) ?? {}; } catch { return {}; } };
  let at = $state(plain ? {} : kept()); // { x, y, w, hidden }
  const keep = () => (localStorage.monitor = JSON.stringify(at));
  $effect(() => { if (at.x == null || !box) return; at.x = Math.max(8, Math.min(at.x, innerWidth - 120)); at.y = Math.max(52, Math.min(at.y, innerHeight - 90)); });
  onMount(() => watch(() => (on && !at.hidden && !moving && !stopped ? shown : null)));
  const more = e => L.v?.obs.scenes.length && shown !== L.v.scenes.privacy && menu(e, [...pictureMenu(shown), null, ["Change this scene", () => editScene(shown), { icon: "note" }]]);
  function drag(e, size) {
    if (plain || e.button || e.target.closest("button")) return;
    e.preventDefault();
    const r = box.getBoundingClientRect(), x = e.clientX, y = e.clientY;
    let moved = false;
    const go = m => {
      if (!moved && Math.hypot(m.clientX - x, m.clientY - y) < 4) return;
      moved = true;
      if (size) at = { ...at, w: Math.max(260, Math.min(innerWidth - 40, r.width + m.clientX - x)), x: at.x ?? r.left, y: at.y ?? r.top };
      else at = { ...at, w: r.width, x: r.left + m.clientX - x, y: r.top + m.clientY - y };
    };
    const up = () => { removeEventListener("pointermove", go); removeEventListener("pointerup", up); if (moved) keep(); };
    addEventListener("pointermove", go); addEventListener("pointerup", up);
  }
</script>

{#if at.hidden}
  <button class="shown" onclick={() => { at = { ...at, hidden: false }; keep(); }}><Icon name="eye" size={17} />Show the picture</button>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="mon" class:loose={at.x != null} class:plain bind:this={box} style:left={at.x != null ? at.x + "px" : null} style:top={at.x != null ? at.y + "px" : null} style:width={at.x != null ? at.w + "px" : null}
    oncontextmenu={more} onpointerdown={e => drag(e)} ondblclick={() => { if (!plain) { at = {}; keep(); } }} title={plain ? null : "Drag it anywhere. Double click puts it back."}>
    {#if stopped}<div class="none">The Virtual Camera is stopped in OBS</div>{:else if image}<img src={image} alt="What OBS shows" draggable="false">{:else}<div class="none">{#if L.v?.obs.scenes.length}<Icon name="screen" size={30} />{:else}OBS is closed{/if}</div>{/if}
    {#if camera}<Camera bind:shows={moving} />{/if}
    {#if !plain}
      <div class="top"><span><Icon name="mute" size={15} />{word}</span>
        {#if L.v?.obs.scenes.length}<button class="edit" title="Change this scene in the overlay editor  O" onclick={() => editScene(shown)}><Icon name="note" size={16} />Edit</button>{/if}
        <button title="Hide the picture" aria-label="Hide the picture" onclick={() => { at = { ...at, hidden: true }; keep(); }}><Icon name="eyeoff" size={17} /></button>
        <button title="Watch it in a tab, and go back in time" aria-label="Open the player" onclick={() => go("player")}><Icon name="out" size={17} /></button>
      </div>
      <i class="grip" onpointerdown={e => { e.stopPropagation(); drag(e, true); }}></i>
    {/if}
  </div>
{/if}

<style>
  .mon { position: relative; aspect-ratio: 16 / 9; border-radius: 18px; overflow: hidden; background: #000; flex: none; box-shadow: 0 8px 24px #0004; cursor: grab; }
  .mon.plain { cursor: default; box-shadow: none; }
  .mon.loose { position: fixed; z-index: 8; box-shadow: 0 18px 50px #000a; }
  img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .none { height: 100%; display: grid; place-items: center; color: #94938f; font-weight: 600; }
  .top { position: absolute; inset: 0 0 auto; padding: 7px 8px 18px 14px; display: flex; align-items: center; gap: 2px; color: #fff; background: linear-gradient(#000b, #0000); font-size: 14px; font-weight: 600; }
  .top span { flex: 1; display: flex; align-items: center; gap: 8px; }
  .top button { width: 32px; height: 32px; min-height: 0; border-radius: 10px; display: grid; place-items: center; } .top button:hover { background: #fff3; } .top .edit { display: flex; align-items: center; gap: 6px; width: auto; padding: 0 10px; font-weight: 600; font-size: 14px; }
  .grip { position: absolute; right: 0; bottom: 0; width: 26px; height: 26px; cursor: nwse-resize; background: linear-gradient(135deg, #0000 58%, #fffc 58% 63%, #0000 63% 74%, #fffc 74% 79%, #0000 79%); }
  .shown { height: 42px; border-radius: 14px; background: var(--panel); color: var(--dim); display: flex; align-items: center; justify-content: center; gap: 9px; font-weight: 600; flex: none; } .shown:hover { background: var(--raised); color: var(--text); }
</style>
