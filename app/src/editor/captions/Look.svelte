<script>
  // The captions of the open video: whether there are any, how they look, and whether they are
  // clips on the timeline.
  import { api, app, doSeq } from "../core.svelte.js";
  import { asClips, wordTracks } from "../captions.svelte.js";
  import { langs } from "../languages.svelte.js";
  import { menu } from "../pop.js";
  import { LIGHTS, lightOf, skinOf } from "../shorts/looks.js";
  import Choose from "../../ui/Choose.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Speech from "./Speech.svelte";
  import Styles from "./Styles.svelte";
  let { it, save } = $props();
  let burn = $state.raw(null), skin = $derived(skinOf(it)), light = $derived(lightOf(it)), clips = $derived(wordTracks().length);
  $effect(() => { app.P.chunks; const id = it.id; api("api/videos/burned?id=" + encodeURIComponent(id)).then(b => (burn = b), () => {}); });
  const more = e => menu(e, [
    ["One more language", langs.made.length ? [...langs.made.map(l => [l.name, () => asClips({ another: true, lang: l.code })]), "-", ["To write by hand", () => asClips({ another: true })]] : () => asClips({ another: true })],
    ["From the words again", () => doSeq({ do: "captions", off: true })],
  ], { under: e.currentTarget });
</script>

<Switch label="Captions" on={!!it.captions} set={v => save({ captions: v })} />
{#if it.captions}
  <div class="set"><span>On the timeline</span>{#if clips}<button class="opens" title="They are clips: pull, split and write them there" onclick={more}>As clips<Icon name="down" size={16} /></button>
    {:else}<button class="opens" title="Each caption becomes a clip to move, split and write anew" disabled={!burn?.captions.length} onclick={() => asClips()}>Make them clips<Icon name="right" size={16} /></button>{/if}</div>
  <Styles {it} {burn} {save} />
  <div class="set"><span>The word said</span><Choose value={light} label="The word said" options={LIGHTS} pick={v => save({ caption_highlight: v || undefined, caption_skin: skin === "plain" ? undefined : skin })} /></div>
  <Speech {it} {save} />
{/if}

<style>
  .opens { display: flex; align-items: center; gap: 6px; font-weight: 600; } .opens :global(svg) { color: var(--dim); } .opens:hover { color: var(--marigold-text); }
</style>
