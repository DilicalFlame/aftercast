<script>
  // How far behind viewers are. A number counts on the stream; the one you see there, on your
  // phone say, tells the difference.
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { L, since, stamp, tell } from "./live.svelte.js";
  let { close } = $props();
  let v = $derived(L.v), saw = $state(""), reads = $state(0);
  let last = $derived(v.log.findLast(e => e.type === "latency.measured")), ago = $derived(last ? Math.round(since(last.t) / 60) : null);
  function sample(e) { e.preventDefault(); if (!/^\d+$/.test(saw.trim())) return; tell("latency_sample", { counter: +saw, at: stamp() }); saw = ""; reads++; }
  const stop = () => { if (v.latency.running) tell("latency"); };
  const leave = () => { stop(); close(); };
</script>

<Dialog label="The delay" width={680} close={leave}>
  <div class="d"><h2>How far behind are they?</h2>
    {#if v.latency.running}
      <p>A number counts on the stream now. Open the stream on your phone and write the number you see there.</p>
      <form onsubmit={sample}><!-- svelte-ignore a11y_autofocus --><input autofocus inputmode="numeric" placeholder="0" aria-label="The number you see on the stream" bind:value={saw}><button class="btn big next" disabled={!saw.trim()}>That is it</button></form>
      <p>{reads ? `${v.latency.s.toFixed(1)} seconds. A second reading makes it surer.` : ""}</p>
      <div class="foot"><button class="btn big raised" onclick={stop}>Done</button></div>
    {:else}
      <div class="num"><b>{v.latency.s.toFixed(1)}</b><span>seconds</span></div>
      <p>{last ? (ago < 1 ? "Measured just now." : `Measured ${ago} min ago.`) : "A guess, not measured yet."} When you ask the chat something, wait this long before you read the answers.</p>
      <div class="foot"><button class="btn big raised" onclick={close}>Close</button><button class="btn big next" onclick={() => { reads = 0; tell("latency"); }}><Icon name="redo" size={18} />{last ? "Measure again" : "Measure it"}</button></div>
    {/if}</div>
</Dialog>

<style>
  .d { padding: 28px 32px 26px; } h2 { font-size: 32px; margin-bottom: 14px; } p { color: var(--dim); font-size: 16px; min-height: 24px; } .num { display: flex; align-items: baseline; gap: 22px; color: var(--moss-text); margin-bottom: 14px; } .num b { font: 800 118px/1 var(--head); letter-spacing: -.03em; } .num span { font: 700 26px var(--head); color: var(--dim); }
  form { display: flex; gap: 10px; margin: 22px 0 14px; } input { width: 210px; height: 74px; border: 0; border-radius: 20px; background: var(--page); outline: 2.5px solid var(--marigold); font: 800 42px var(--head); text-align: center; } form .btn { height: 74px; border-radius: 20px; }
  .foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 24px; }
</style>
