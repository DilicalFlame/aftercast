<script>
  // Of captions: whether they say who speaks, and the language they are in. Shown where there
  // are several people, or the words in another language.
  import { untrack } from "svelte";
  import Choose from "../../ui/Choose.svelte";
  import { app } from "../core.svelte.js";
  import { langs, loadLanguages, nameOf } from "../languages.svelte.js";
  import { WHO } from "../shorts/looks.js";
  let { it, save } = $props();
  $effect(() => { app.P.chunks; untrack(loadLanguages); });
</script>

{#if app.P.people?.length > 1}<div class="set"><span>Who speaks</span><Choose label="Who speaks" value={it.caption_who ?? ""} options={WHO} pick={v => save({ caption_who: v || undefined })} /></div>{/if}
{#if langs.made.length}<div class="set"><span>In</span><Choose label="The language of the captions" value={it.caption_lang ?? ""} options={[["", nameOf(langs.said)], ...langs.made.map(l => [l.code, l.name])]} pick={v => save({ caption_lang: v || undefined })} /></div>{/if}
