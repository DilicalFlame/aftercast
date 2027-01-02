<script>
  // A caption as it is burned in: its look, and the word being said at second `t`. In a box of
  // the class `burn`, whose height its letters go by.
  import { isStrong, moved } from "./rules.js";
  import { lightOf, skinOf } from "../shorts/looks.js";
  // it: what the captions of a video look like. words: [from, the word, to]. text: all of it.
  let { it, who = 1, words, text, t, style = "", tuned = false, ...more } = $props();
  let light = $derived(lightOf(it)), skin = $derived(skinOf(it)), strong = $derived(it.caption_strong);
  let saying = $derived(Math.max(0, words.findLastIndex(w => w[0] <= t)));
  let single = $derived(!light && !words.some(w => isStrong(strong, w[1])));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="cap {skin} at-{it.caption_place ?? (skin === "one" ? "middle" : "bottom")} hl-{light} who-{who ? ((who - 1) % 6) + 1 : 1}" class:tuned {style} {...more}
  >{#if single}{text}{:else}{#each words as w, i}<i class:on={i === saying} class:strong={isStrong(strong, w[1])} data-w={light === "sweep" ? w[1].trim() : null} style={moved(light, t - w[0], words[i + 1] && t >= words[i + 1][0] ? t - words[i + 1][0] : null, (w[2] ?? w[0]) - w[0])}>{w[1].trim()}</i>{" "}{/each}{/if}</span>
