<script>
  // Which scene collection of OBS is open, and the others: each has scenes of its own.
  import { L, tell } from "../live/live.svelte.js";
  import { say } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Rename from "../ui/Rename.svelte";
  let v = $derived(L.v), sets = $derived(v?.obs.collections ?? { all: [] }), naming = $state(false), me = $state();
  let busy = $derived(!!v?.begun && !v.state.ended && v.kind !== "overlays");
  const list = e => busy || menu(e, ["Scene collections", ...sets.all.map(c => [c, () => c === sets.current || tell("collection", { name: c }), { icon: "folder", on: c === sets.current }]), null, ["New collection", () => (naming = true), { icon: "plus" }]], { under: me });
  function make(name) { naming = false; if (!name) return; if (sets.all.includes(name)) return say(`There is a collection ${name} already`); tell("collection", { name, new: true }); }
</script>

{#if sets.all.length}
  <footer bind:this={me}>
    {#if naming}<div class="name"><Icon name="folder" size={18} /><Rename value="" done={make} /></div>
    {:else}<button disabled={busy} aria-haspopup="menu" title={busy ? "Every scene changes with it: not while it is live" : `${sets.current}. Another collection has scenes of its own`} onclick={list} oncontextmenu={list}><Icon name="folder" size={18} /><span><small>Collection</small><b>{sets.current}</b></span><i><Icon name="down" size={15} /></i></button>{/if}
  </footer>
{/if}

<style>
  footer { flex: none; margin-top: 8px; } button, .name { width: 100%; height: 48px; padding: 0 14px 0 12px; border-radius: 14px; background: var(--raised); display: flex; align-items: center; gap: 12px; text-align: left; } button:not(:disabled):hover { background: var(--hover); } footer :global(svg) { flex: none; color: var(--dim); }
  span { flex: 1; min-width: 0; display: grid; line-height: 1.25; } b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 12.5px; } i { rotate: 180deg; display: grid; }
</style>
