<script>
  // The four looks, each drawn in its own colours.
  import { shell, theme } from "../shell/shell.svelte.js";
  const LOOKS = [["light", "Light"], ["graphite", "Graphite"], ["black", "Black"], ["windows", "Like Windows"]];
</script>

{#snippet picture(name)}<span class="pic" data-theme={name}><i class="a"></i><i class="b"></i><i class="c"></i><i class="c"></i><i class="c"></i></span>{/snippet}

<div class="looks" role="radiogroup" aria-label="Look">
  {#each LOOKS as [id, name]}
    <button role="radio" aria-checked={shell.look.theme === id} onclick={() => theme(id)}>
      <span class="frame">{#if id === "windows"}{@render picture("graphite")}<span class="half">{@render picture("light")}</span>{:else}{@render picture(id)}{/if}</span>{name}
    </button>
  {/each}
</div>

<style>
  .looks { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px; margin-bottom: 28px; }
  button { display: block; text-align: left; font-weight: 500; font-size: 16px; color: var(--dim); } [aria-checked="true"] { color: var(--text); font-weight: 700; }
  .frame { display: block; position: relative; aspect-ratio: 270 / 168; border-radius: 20px; overflow: hidden; box-shadow: 0 0 0 1px var(--line); margin-bottom: 12px; transition: box-shadow .12s; } button:hover .frame { box-shadow: 0 0 0 3px var(--hover); } [aria-checked="true"] .frame { box-shadow: 0 0 0 4px var(--marigold) !important; }
  .pic { position: absolute; inset: 0; padding: 11% 4.4% 5%; display: grid; grid-template-columns: repeat(6, 1fr); grid-template-rows: 3fr 2fr; gap: 7%  4%; background: linear-gradient(var(--ink) 10%, var(--page) 10%); padding-top: 17px; padding-top: calc(10% + 6px); }
  .half { position: absolute; inset: 0; clip-path: inset(0 50% 0 0); }
  .a, .b, .c { border-radius: 11px; } .a { grid-column: span 4; background: var(--red); } .b { grid-column: span 2; background: var(--marigold); } .c { grid-column: span 2; background: var(--panel); }
</style>
