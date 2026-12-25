<script>
  // What is in the status bar and in which order, and how it moves.
  import { onMount } from "svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import { O, bar, setBar, setFrame, title } from "./store.svelte.js";
  // The bar says when it cannot hold all of it.
  let full = $state(false);
  onMount(() => { const heard = e => { if (e.data?.aftercast === "barfit") full = e.data.overflow; }; addEventListener("message", heard); return () => removeEventListener("message", heard); });
  let held = $state(null), over = $state(null), ids = $derived(bar());
  function drop(to) { const order = ids.filter(x => x !== held); order.splice(ids.indexOf(to), 0, held); if (held && held !== to) setBar({ order }); held = over = null; }
  const step = (e, id) => { const by = { ArrowUp: -1, ArrowDown: 1 }[e.key], i = ids.indexOf(id); if (!by || !e.altKey || !ids[i + by]) return; e.preventDefault(); const order = ids.filter(x => x !== id); order.splice(i + by, 0, id); setBar({ order }); };
</script>

<h3>What is in it</h3>
{#each ids as id (id)}
  <div class="part" class:off={!O.d.frames[id].dock} class:over={over === id && held} role="listitem" aria-label={title(id)} draggable="true" title="Drag it to change the order (Alt and the arrow keys do too)" onkeydown={e => step(e, id)}
    ondragstart={e => { held = id; e.dataTransfer.effectAllowed = "move"; }} ondragend={() => (held = over = null)} ondragover={e => { if (held) { e.preventDefault(); over = id; } }} ondrop={e => { e.preventDefault(); drop(id); }}>
    <i></i><Switch label={title(id)} on={O.d.frames[id].dock} set={dock => setFrame(id, { dock })} /></div>
{/each}
{#if full && !O.d.bar.marquee}<p>It is too full, so parts of it overlap. Turn one off, or let it scroll.</p>{/if}
<h3>Movement</h3>
<Switch label="Animate each part" on={O.d.bar.animate} set={animate => setBar({ animate })} />
<Switch label="Scroll like a ticker" on={O.d.bar.marquee} set={marquee => setBar({ marquee })} />
{#if O.d.bar.marquee}<Slide label="How fast" min={10} max={300} value={O.d.bar.speed} onchange={speed => setBar({ speed })} />{/if}
<Switch label="Show how many watch" on={O.d.bar.extras.includes("viewers")} set={on => setBar({ extras: on ? [...O.d.bar.extras, "viewers"] : O.d.bar.extras.filter(x => x !== "viewers") })} />

<style>
  h3 { font-size: 15px; margin: 14px 0 7px; } h3:first-child { margin-top: 4px; }
  p { color: var(--rose-text, var(--rose)); font-size: 14px; padding-top: 6px; } .part :global(button) { flex: 1; width: auto; min-width: 0; }
  .part { display: flex; align-items: center; gap: 12px; min-height: 36px; position: relative; } .part.off { color: var(--dim); } .part.over::before { content: ""; position: absolute; left: 0; right: 0; top: -1px; height: 2px; background: var(--marigold); }
  i { width: 12px; height: 8px; flex: none; cursor: grab; background: radial-gradient(circle, var(--faint) 1.2px, #0000 1.6px) 0 0 / 4px 4px; }
</style>
