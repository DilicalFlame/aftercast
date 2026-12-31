<script>
  // A side panel in parts: a strip of icons down its left edge, and beside it the part that is
  // open. An icon is dragged along the strip to move it. The order and the open part are kept on
  // this computer, by `name`. `tabs`: { id, icon, label, dot }.
  import Icon from "./Icon.svelte";
  import { sorted } from "./order.js";
  let { name, tabs, at = $bindable(), part, foot, label } = $props();
  const key = "side." + name;
  let kept = $state.raw([]);
  try { const was = JSON.parse(localStorage.getItem(key)); kept = was.order; at ??= was.at; } catch { /* as at first */ }
  let row = $derived(sorted(tabs, kept)), open = $derived(tabs.some(t => t.id === at) ? at : tabs[0]?.id);
  const keep = () => localStorage.setItem(key, JSON.stringify({ order: kept, at }));
  let held = $state(null), over = $state(null);
  function drop(e, before) {
    e.preventDefault();
    if (held && held !== before) {
      const ids = row.map(t => t.id).filter(id => id !== held);
      ids.splice(before ? ids.indexOf(before) : ids.length, 0, held);
      kept = [...ids, ...kept.filter(id => !ids.includes(id))]; keep();
    }
    held = over = null;
  }
  const above = (e, id) => { if (held) { e.preventDefault(); over = id; } };
</script>

<aside class="side" class:one={tabs.length < 2} aria-label={label}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav aria-label="Its parts" ondragend={() => (held = over = null)}>
    {#each row as t (t.id)}
      <button class:on={t.id === open} class:before={over === t.id && held !== t.id} aria-pressed={t.id === open} aria-label={t.label} title="{t.label}. Drag to move it" draggable="true" data-tab={t.id}
        onclick={() => { at = t.id; keep(); }} ondragstart={e => { held = t.id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", t.id); }}
        ondragover={e => above(e, t.id)} ondrop={e => drop(e, t.id)}><Icon name={t.icon} size={19} />{#if t.dot}<i></i>{/if}</button>
    {/each}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="rest" class:before={over === "end"} ondragover={e => above(e, "end")} ondrop={e => drop(e, null)}></div>
  </nav>
  <div class="part" data-part={open}>
    {#if open}{@render part(open)}{/if}
    {@render foot?.(open)}
  </div>
</aside>

<style>
  .side { min-height: 0; min-width: 0; border-radius: 24px; background: var(--panel); overflow: hidden; display: grid; grid: minmax(0, 1fr) / 48px minmax(0, 1fr); }
  .one { grid-template-columns: minmax(0, 1fr); } .one nav { display: none; }
  nav { display: flex; flex-direction: column; gap: 4px; padding: 10px 0 10px 6px; background: color-mix(in srgb, var(--page) 45%, transparent); overflow-y: auto; scrollbar-width: none; }
  nav button { position: relative; flex: none; width: 42px; height: 42px; border-radius: 13px 0 0 13px; display: grid; place-items: center; color: var(--dim); } nav button:hover { color: var(--text); }
  nav .on { background: var(--panel); color: var(--marigold-text) !important; }
  nav i { position: absolute; right: 7px; top: 7px; width: 8px; height: 8px; border-radius: 50%; background: var(--marigold); }
  .before::before { content: ""; position: absolute; left: 4px; right: 6px; top: -3px; height: 2px; background: var(--marigold); }
  .rest { position: relative; flex: 1; min-height: 12px; }
  .part { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
</style>
