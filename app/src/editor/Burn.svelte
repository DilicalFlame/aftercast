<script>
  // What is burned into a video: its captions, and the keys that were pressed. Drawn over
  // the picture as they will be, moved by dragging and sized with the wheel.
  import { untrack } from "svelte";
  import { everyFrame } from "./frames.js";
  import Drawn from "./captions/Drawn.svelte";
  import { app, api, audio, toEdit } from "./core.svelte.js";
  import { tlx } from "./seq.svelte.js";
  // video: the video with its item. save: keeps a change of it. at: the second of the video,
  // else where the edit's player is. upright: over an upright frame.
  let { video, save, at, upright = false } = $props();
  let it = $derived(video.item), burn = $state.raw(null), now = $state(0);
  $effect(() => {
    const id = it.id; JSON.stringify(video.cuts); it.caption_words; it.caption_skin; it.caption_who; it.caption_lang; app.P.chunks; if (!tlx.held) app.Q?.seq;
    let live = true;
    api("api/videos/burned?id=" + encodeURIComponent(id)).then(b => { if (live) burn = b; }, () => {});
    return () => { live = false; };
  });
  $effect(() => { if (untrack(() => at) !== undefined) return; return everyFrame(() => { const t = toEdit(audio.currentTime); if (Math.abs(t - now) > 0.03) now = t; }); });
  let pos = $derived(at ?? now);
  let cap = $derived(burn?.captions.find(c => pos >= c[0] && pos < c[1]));
  let words = $derived(cap ? burn.words.filter(w => w[0] >= cap[0] - 0.0005 && w[0] < cap[1]) : []); // the caption word by word
  let pressed = $derived(burn?.keys.filter(l => pos >= l.start && pos < l.end) ?? []);

  let held = $state(null); // { key, t } while it is dragged
  const tune = key => (held?.key === key ? held.t : it[key]) ?? {};
  // An export's letters are so high from the top of the tallest to the bottom of the deepest, the
  // page's by their square: how much of the one the other is, for a typeface.
  const ems = {};
  function emOf(font) {
    return (ems[font] ??= (() => { const g = document.createElement("canvas").getContext("2d"); g.font = `700 100px '${font}', Arial`; const m = g.measureText("x"); return +(100 / (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent)).toFixed(3); })());
  }
  const look = (t, sans) => `${t.at ? `left:${t.at[0] * 100}%;top:${t.at[1] * 100}%;` : ""}--k:${t.scale ?? 1};${t.font || sans ? `--em:${emOf(t.font || sans)};font-family:'${t.font || sans}', Arial, var(--hindi), sans-serif` : ""}`;
  const set = (key, patch) => save({ [key]: { ...it[key], ...patch } });
  function drag(e, key) {
    if (e.button) return; e.preventDefault(); e.stopPropagation();
    const el = e.target.closest(".key, .cap"), frame = el.closest(".burn").getBoundingClientRect(), r = (key === "keys_tune" && e.currentTarget.classList.contains("tuned") ? e.currentTarget : el).getBoundingClientRect();
    const mx = r.left + r.width / 2, my = r.top + r.height / 2, x0 = e.clientX, y0 = e.clientY;
    const near = v => (Math.abs(v - 0.5) < 0.012 ? 0.5 : +Math.max(0, Math.min(1, v)).toFixed(3));
    const move = ev => { held = { key, t: { ...it[key], at: [near((mx + ev.clientX - x0 - frame.left) / frame.width), near((my + ev.clientY - y0 - frame.top) / frame.height)] } }; };
    addEventListener("pointermove", move);
    addEventListener("pointerup", () => { removeEventListener("pointermove", move); if (held) set(key, held.t).then(() => (held = null)); }, { once: true });
  }
  const size = key => el => { // heard here first, so that the canvas does not zoom
    const f = e => { e.preventDefault(); e.stopPropagation(); set(key, { scale: +Math.max(0.4, Math.min(3, (it[key]?.scale ?? 1) * (e.deltaY < 0 ? 1.08 : 1 / 1.08))).toFixed(2) }); };
    el.addEventListener("wheel", f, { passive: false }); return () => el.removeEventListener("wheel", f);
  };
</script>

{#if burn}
  <div class="burn k-{it.keys_place ?? 'bottom-left'}" class:up={upright}>
    {#if it.keys_overlay && pressed.length}
      {@const t = tune("keys_tune")}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="keysbox" class:tuned={!!t.at} style={look(t)} title="Drag to move; the wheel sizes it" onpointerdown={e => drag(e, "keys_tune")} {@attach size("keys_tune")}>
        {#each pressed as l}<span class="key {it.keys_skin ?? 'boxed'}" class:chip={l.style === "Chip"} style:--slot={l.slot}>{l.text}</span>{/each}
      </div>
    {/if}
    {#if it.captions && cap}
      {@const t = tune("caption_tune")}
      <Drawn {it} who={cap[3]} {words} text={cap[2]} t={pos} tuned={!!t.at} style={look(t, burn.font)} title="Drag to move; the wheel sizes it" onpointerdown={e => drag(e, "caption_tune")} {@attach size("caption_tune")} />
    {/if}
  </div>
{/if}
