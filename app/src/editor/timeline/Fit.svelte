<script>
  // At the end of a song that was just pulled: have it end there with its own ending, and the
  // other ways to do that. It goes when something else is taken in hand.
  import { ax, play, seekTo, un } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import { tlx } from "../seq/clips.svelte.js";
  import { fitSong, song } from "../seq/music.svelte.js";
  // `X`: a second of the recording in pixels; `top`: of the song's row.
  let { X, W, top } = $props();
  const WAYS = [0, 1, 2];
  let all = $derived(song(tlx.fit.id)), at = $derived(all ? X(all.at(-1).end) : 0), nth = $derived(tlx.fit.nth ?? -1), busy = $state(false);
  async function go(n) { busy = true; await fitSong(tlx.fit.id, tlx.fit.to, n); busy = false; }
  // From a little before its first join on.
  const hear = () => { seekTo(un(Math.max(0, ax(all[1]?.start ?? all[0].end) - 4))); play(); };
  $effect(() => { if (!busy && !all?.some(c => c.id === tlx.clip)) tlx.fit = null; });
</script>

{#if all}
  <div class="fit" style:left="{Math.max(6, Math.min(W - 262, at - 262))}px" style:top="{top - 44}px" role="group" aria-label="Fit the song" onpointerdown={e => e.stopPropagation()}>
    {#if nth < 0}<button class="go" disabled={busy} title="It is cut where it goes on alike, and keeps its real ending" onclick={() => go(0)}><Icon name="music" size={16} />Fit the song to this end</button>
    {:else}<span>Way</span>{#each WAYS as n (n)}<button aria-pressed={nth === n} disabled={busy} title="Another way to cut it" onclick={() => go(n)}>{n + 1}</button>{/each}<button class="go" title="From just before it is cut" onclick={hear}><Icon name="play" size={15} />Hear it</button>{/if}
    <button class="x" aria-label="Close" title="Leave it" onclick={() => (tlx.fit = null)}><Icon name="close" size={15} /></button>
  </div>
{/if}

<style>
  .fit { position: absolute; z-index: 3; display: flex; align-items: center; gap: 2px; height: 38px; padding: 0 5px 0 6px; border-radius: 13px; background: var(--raised); box-shadow: 0 6px 22px #0007; width: 256px; }
  span { padding: 0 6px; color: var(--dim); font-size: 14px; } button { height: 28px; min-width: 28px; border-radius: 9px; display: flex; align-items: center; justify-content: center; gap: 7px; font-weight: 600; font-size: 14px; } button:hover { background: var(--hover); } [aria-pressed="true"] { background: var(--text); color: var(--page); }
  .go { flex: 1; padding: 0 8px; } .go :global(svg) { color: var(--marigold-text); } .x { color: var(--dim); }
</style>
