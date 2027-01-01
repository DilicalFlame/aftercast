<script>
  // One file on the wall. With the pointer on it, it plays where it is.
  import Icon from "../ui/Icon.svelte";
  import { clock } from "../lib/time.js";
  import { bars, COLOURS, colour, name, shape, stars } from "./assets.js";
  // src and thumb: of a file that is not in the library yet.
  let { a, on = false, tick = false, note = "", src = `/asset/file/${a.id}`, thumb = a.thumb && `/asset/thumb/${a.id}`, ...rest } = $props();
  let live = $state(false), timer;
  const enter = () => { timer = setTimeout(() => (live = true), 180); }, leave = () => { clearTimeout(timer); live = false; };
  // A scene of a film plays its own stretch.
  const keep = v => { if (a.start != null && (v.currentTime < a.start - 0.2 || v.currentTime >= a.end)) v.currentTime = a.start; };
  let frames = $derived(a.kind === "video" && a.len && a.id && typeof a.id === "number"), r = $derived(shape(a));
</script>

<button class="card" class:on aria-pressed={on} title={name(a)} style:flex="{r * 100} 0 {r * 176}px" onpointerenter={enter} onpointerleave={leave} {...rest}>
  {#if a.kind === "audio"}<span class="wave" class:live>{#each bars(a.id) as h}<i style:height="{h}%"></i>{/each}</span><span class="name">{name(a)}</span>{#if live && src}<audio {src} autoplay></audio>{/if}
  {:else if thumb}<img src={thumb} alt="" loading="lazy" draggable="false" class:frames>
  {:else}<span class="wait"><Icon name={a.kind === "video" ? "film" : "pic"} size={26} /></span>{/if}
  {#if live && a.kind === "video" && src}<video {src} muted autoplay playsinline loop={a.start == null} onloadedmetadata={e => keep(e.target)} ontimeupdate={e => keep(e.target)}></video>{:else if live && a.kind === "gif" && src}<img class="moving" {src} alt="">{/if}
  {#if note}<small class="note">{note}</small>{:else if a.len}<small>{clock(a.len)}</small>{:else if a.kind === "gif"}<small>GIF</small>{/if}
  {#if a.tags && (stars(a) || colour(a))}<em style:color={COLOURS[colour(a)] ?? null}>{"★".repeat(stars(a)) || "●"}</em>{/if}
  {#if tick && on}<b><Icon name="check" size={16} /></b>{/if}
</button>

<style>
  .card { position: relative; height: 176px; min-width: 0; max-width: 480px; border-radius: 14px; overflow: hidden; background: var(--panel); padding: 0; content-visibility: auto; } .card:disabled { opacity: 1; cursor: default; } .card:disabled img { opacity: .45; } .card.on::after { content: ""; position: absolute; inset: 0; border-radius: 14px; box-shadow: inset 0 0 0 4px var(--marigold); } .card:focus-visible { outline: 3px solid var(--marigold); outline-offset: 1px; }
  img, video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } /* the middle of the three moments a video's picture has */ img.frames { width: 300%; max-width: none; left: -100%; }
  .wait { display: grid; place-items: center; height: 100%; color: var(--faint); }
  .wave { position: absolute; inset: 26px 18px 52px; display: flex; align-items: center; gap: 2px; } .wave i { flex: 1; border-radius: 2px; background: var(--faint); } .wave.live i { background: var(--marigold); }
  .name { position: absolute; left: 18px; right: 18px; bottom: 14px; text-align: left; font-size: 14px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  small { position: absolute; right: 9px; bottom: 9px; padding: 2px 8px; border-radius: 8px; background: #000a; color: #fff; font-size: 12.5px; font-weight: 500; } small.note { right: auto; bottom: auto; left: 9px; top: 9px; } .wave ~ small { top: 9px; bottom: auto; }
  em { position: absolute; left: 9px; top: 9px; padding: 1px 7px; border-radius: 8px; background: #000a; color: var(--marigold); font: 500 13px/20px var(--ui); letter-spacing: -1px; }
  b { position: absolute; right: 11px; top: 11px; width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; background: var(--marigold); color: var(--on-marigold); }
</style>
