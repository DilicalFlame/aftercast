<script>
  // Studio mode: what viewers see now, and the button that puts on what was got ready.
  import ScenePic from "../live/ScenePic.svelte";
  import { L, tell } from "../live/live.svelte.js";
  import { pictureMenu } from "../live/picture.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Camera from "./Camera.svelte";
  import { ALL, O } from "./store.svelte.js";
  let { on } = $props();
  let v = $derived(L.v), scene = $derived(v.state.scene), airing = $derived(v.begun && !v.state.ended && v.kind !== "overlays"), shows = $state(false);
  let comes = $derived(v.obs.transitions.own[O.scene]?.name ?? v.obs.transitions.current);
</script>

<section aria-label="What viewers see">
  <div class="seen" role="presentation" title="Viewers go on seeing this until you put the other on" oncontextmenu={e => menu(e, pictureMenu(scene))}>{#if !shows}<ScenePic {scene} />{/if}{#if on && v.obs.camera}<Camera bind:shows />{/if}{#if !v.obs.camera}<button onclick={() => tell("camera")}><Icon name="play" size={16} />Start the picture</button>{/if}<b><i class:live={airing}></i><span>{scene}</span></b></div>
  <button class="btn next" disabled={O.scene === ALL} title={O.scene === ALL ? "Choose a scene to get ready" : `${O.scene}, with ${comes}. Overlays, settings and filters do not wait for it`} onclick={() => tell("scene", { name: O.scene })}><Icon name="live" size={18} />Put it on</button>
</section>

<style>
  section { flex: none; padding: 8px; border-radius: 20px; background: var(--panel); display: grid; gap: 8px; }
  .seen { position: relative; aspect-ratio: 16 / 9; border-radius: 14px; overflow: hidden; background: #101116; color: #cfcdc8; display: grid; place-items: center; } .seen button { position: relative; display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 12px; border-radius: 11px; font-weight: 600; font-size: 14px; } .seen button:hover { background: #fff2; }
  b { position: absolute; left: 7px; bottom: 7px; max-width: calc(100% - 14px); height: 24px; padding: 0 10px; border-radius: 8px; background: #000b; color: #fff; display: flex; align-items: center; gap: 7px; font-size: 13px; } span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } i { flex: none; width: 8px; height: 8px; border-radius: 50%; background: #94cfa0; } .live { background: var(--red); }
  .btn { justify-content: center; }
</style>
