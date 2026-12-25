<script>
  import { count } from "../lib/time.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { L, recording, tell } from "./live.svelte.js";
  import Monitor from "./Monitor.svelte";
  let { close } = $props();
  let v = $derived(L.v), has = $derived(v.obs.scenes.includes(v.scenes.ending));
  // svelte-ignore state_referenced_locally
  let s = $state(L.v.end_screen_s);
  let times = $derived([...new Set([10, 30, 60, L.v.end_screen_s])].filter(Boolean).sort((a, b) => a - b));
  let open = $derived(v.state.questions.filter(q => q.state === "open").length), pretend = $derived(v.kind === "rehearse");
  const word = n => n < 60 ? `${n} s` : n % 60 ? `${Math.floor(n / 60)} min ${n % 60} s` : `${n / 60} min`;
</script>

<Dialog label="End it" width={has ? 720 : 520} {close}>
  <div class="d"><h2>{pretend ? "End the rehearsal?" : "End the stream?"}</h2>
    <div class="two" class:has>
      {#if has}<div class="pic"><Monitor plain scene={v.scenes.ending} /></div>{/if}
      <div>{#if has}<small>Your ending shows for</small><div class="chips">{#each times as n}<button aria-pressed={s === n} onclick={() => (s = n)}>{word(n)}</button>{/each}<button aria-pressed={s === 0} onclick={() => (s = 0)}>Skip it</button></div>{/if}
        <p>{pretend ? "Then it is over. Nothing went to YouTube." : `Then OBS stops sending${recording(v) ? " and recording" : ""}, and YouTube keeps the video.`}</p>
        {#if open}<p class="next">{open === 1 ? "One question is" : count(open, "question").replace(/^./, c => c.toUpperCase()) + " are"} still waiting</p>{/if}</div>
    </div>
    <div class="foot"><button class="btn big raised" onclick={close}>{pretend ? "Go on" : "Stay live"}</button><button class="btn big {pretend ? 'next' : 'stop'}" onclick={() => { tell("end", { screen_s: has ? s : 0 }); close(); }}><Icon name="live" size={18} />{pretend ? "End the rehearsal" : "End the stream"}</button></div></div>
</Dialog>

<style>
  .d { padding: 26px 28px 24px; } h2 { font-size: 30px; margin-bottom: 20px; } .has { display: grid; grid-template-columns: 1fr 1fr; gap: 28px; } small { color: var(--dim); font-size: 14px; } .chips { margin: 8px -4px 0; flex-wrap: wrap; } p { margin-top: 18px; color: var(--dim); } p.next { color: var(--marigold-text); font-weight: 600; }
  .foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 26px; }
</style>
