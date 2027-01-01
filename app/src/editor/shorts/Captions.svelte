<script>
  // The captions of a short: whether there are any, and how they look.
  import { fonts } from "../elements.svelte.js";
  import Choose from "../../ui/Choose.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Slide from "../../ui/Slide.svelte";
  import { SKINS, LIGHTS, FACES, skinOf, lightOf } from "./looks.js";
  // burn: the words and the keys said and pressed in it.
  let { it, short, frame, burn } = $props();
  let none = $derived(burn && !burn.words.length && !burn.captions.length ? "No words to caption" : "");
  const capLook = change => { const k = change.skin ?? skinOf(it), h = change.light ?? lightOf(it); return short.save({ caption_skin: k === "plain" ? undefined : k, caption_highlight: h || undefined }); };
  // Moved, sized and set in another face by hand (see ac-render's `Tune`).
  function setTune(key, patch) {
    const t = { ...it[key], ...patch };
    for (const k of Object.keys(t)) if (t[k] === undefined || t[k] === "" || (k === "scale" && t[k] === 1)) delete t[k];
    return short.save({ [key]: Object.keys(t).length ? t : undefined });
  }
  let sample = $derived.by(() => { // two words said in it that fit a tile, the second one lit
    const said = (burn?.words ?? []).slice(0, 60).map(w => w[1].trim().replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{M}\p{N}]+$/gu, ""));
    const i = said.findIndex((w, i) => w.length > 2 && said[i + 1]?.length > 3 && w.length + said[i + 1].length < 13);
    return i < 0 ? ["your", "words"] : [said[i], said[i + 1]];
  });
</script>

<header><h2>Captions</h2><Switch hidden label="Captions" title={none} disabled={!!none} on={!!it.captions} set={v => short.save({ captions: v })} /></header>
{#if it.captions}{@const t = it.caption_tune ?? {}}{@const high = t.at ? Math.round((1 - t.at[1]) * 100) : 100 - (it.caption_place === "top" ? 12 : it.caption_place === "middle" ? 50 : ["big", "yellow"].includes(skinOf(it)) && frame.up ? 77 : 92)}
  <div class="looks">{#each SKINS as s}<button aria-pressed={skinOf(it) === s} aria-label={s} style:font-family={t.font ? `'${t.font}'` : null} onclick={() => capLook({ skin: s })}><span class="{s} {lightOf(it)}">{sample[0]} <i>{sample[1]}</i></span></button>{/each}</div>
  <div class="set"><span>The word said</span><Choose label="The word said" value={lightOf(it)} options={LIGHTS} pick={v => capLook({ light: v })} /></div>
  <div class="set"><span>Letters</span><Choose label="Letters" value={t.font ?? ""} options={[["", "The theme's"], ...[...new Set([...fonts.burnable, ...FACES])].map(f => [f, f])]} pick={v => setTune("caption_tune", { font: v })} /></div>
  <div class="set"><span>Words at once</span><Choose label="Words at once" value={it.caption_words ?? 0} options={[[0, "As many as fit"], ...[1, 2, 3, 4, 5, 6].map(n => [n, String(n)])]} pick={v => short.save({ caption_words: v || undefined })} /></div>
  <Slide label="Size" value={Math.round((t.scale ?? 1) * 100)} min={40} max={300} step={5} say={v => v + "%"} onchange={v => setTune("caption_tune", { scale: v / 100 })} />
  <Slide label="Height" value={high} min={4} max={96} say={v => v + "%"} onchange={v => setTune("caption_tune", { at: [t.at?.[0] ?? 0.5, +(1 - v / 100).toFixed(3)] })} />
  {#if t.at || t.scale || t.font}<button class="quiet" onclick={() => short.save({ caption_tune: undefined })}>As it was</button>{/if}
{/if}

<style>
  .looks { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin-bottom: 8px; } .looks button { height: 78px; border-radius: 16px; background: #14151a; color: #fff; font: 700 19px Figtree, var(--hindi), sans-serif; overflow: hidden; }
  .looks [aria-pressed="true"] { box-shadow: 0 0 0 3px var(--marigold); } .looks span { padding: 1px 9px; border-radius: 8px; } .looks .plain { font-weight: 500; font-size: 16px; }
  .looks .box { display: inline; height: auto; background: rgb(255 255 255 / .16); font-size: 16px; font-weight: 500; } .looks i { font-style: normal; } .looks .yellow, .looks .colour i { color: #ffe600; } .looks .yellow.colour i { color: #fff; }
  .looks .underline i { text-decoration: underline; } .looks .pop i { font-size: 1.18em; }
  .quiet { align-self: flex-start; margin-left: -8px; }
</style>
