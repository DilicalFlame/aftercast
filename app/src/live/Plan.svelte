<script>
  // The chapters planned for a recording: written in place, in the order they come.
  import { tick } from "svelte";
  import { api } from "../lib/api.js";
  import { fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { L } from "./live.svelte.js";
  import { plan, written } from "./times.js";
  let items = $derived(plan(L.v.outline)), box = $state();
  const save = next => api("/engine/live/plan", { text: written(next) }).catch(fail);
  const set = (i, change) => save(items.map((it, n) => (n === i ? { ...it, ...change } : it)));
  let adding = $state(false);
  async function add() { adding = true; await tick(); box.querySelector(".new").focus(); }
  const move = (i, by) => { const next = [...items]; next.splice(i + by, 0, ...next.splice(i, 1)); save(next); };
</script>

<div class="panel" bind:this={box}>
  <div class="head"><h2>Your plan</h2><button class="btn" onclick={add}><Icon name="plus" size={16} />Add</button></div>
  {#each items as it, i (i + it.title)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="it" oncontextmenu={e => menu(e, [i ? ["Move up", () => move(i, -1)] : null, i < items.length - 1 ? ["Move down", () => move(i, 1)] : null, ["Remove it", () => save(items.filter((_, n) => n !== i)), { bad: true }]].filter(Boolean))}>
      <small>{i + 1}</small><input aria-label="Chapter" value={it.title} maxlength="100" onchange={e => set(i, { title: e.target.value })} onkeydown={e => e.key === "Enter" && e.target.blur()}>
      <span><input aria-label="Minutes" inputmode="numeric" value={it.min || ""} placeholder="0" onchange={e => set(i, { min: Math.min(999, parseInt(e.target.value) || 0) })} onkeydown={e => e.key === "Enter" && e.target.blur()}>min</span></div>
  {/each}
  {#if adding || !items.length}
    <div class="it"><small>{items.length + 1}</small><input class="new" aria-label="Next chapter" placeholder={items.length ? "What comes next?" : "What comes first?"} maxlength="100"
      onblur={e => { if (e.target.value.trim()) { save([...items, { title: e.target.value, min: 0 }]); e.target.value = ""; } adding = false; }}
      onkeydown={async e => { if (e.key === "Enter" && e.target.value.trim()) { await save([...items, { title: e.target.value, min: 0 }]); e.target.value = ""; } else if (e.key === "Escape") { e.target.value = ""; adding = false; } }}></div>
  {/if}
</div>

<style>
  .panel { padding: 14px 12px; flex: 1; } .head { display: flex; justify-content: space-between; align-items: center; padding: 0 0 6px 10px; } h2 { font-size: 20px; } .btn { height: 36px; padding: 0 12px; border-radius: 12px; font-size: 14px; }
  .it { display: flex; align-items: center; height: 40px; padding: 0 12px; border-radius: 12px; } .it:hover { background: var(--raised); } small { width: 28px; color: var(--dim); font-size: 14px; }
  input { border: 0; background: none; outline: none; min-width: 0; font-weight: 500; user-select: text; } .it > input { flex: 1; } input:focus { box-shadow: 0 2px 0 var(--marigold); }
  span { color: var(--dim); font-size: 14px; } span input { width: 34px; text-align: right; margin-right: 5px; font-weight: 400; }
</style>
