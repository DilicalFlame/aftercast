<script>
  // The tab of a stream, a recording or a rehearsal: getting ready, while it goes on, and after.
  import { onMount, untrack } from "svelte";
  import { clock } from "../lib/time.js";
  import { shell, go, fail } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import AskObs from "./AskObs.svelte";
  import { L, already, start, want, tell, leave, length, over, paused, since } from "./live.svelte.js";
  import OnAir from "./OnAir.svelte";
  import Over from "./Over.svelte";
  import Ready from "./Ready.svelte";
  import Recording from "./Recording.svelte";
  import SignIn from "./SignIn.svelte";

  let { id, place, on } = $props();
  let kind = $derived(place.split(/[/?]/)[0]);
  let v = $derived(L.v), other = $derived(v?.begun && !over(v) && v.kind !== kind);
  let count = $state(null), link = $state("");
  const NAMES = { live: "Go live", record: "Record", rehearse: "Rehearsal" };

  // Looked at with nothing there of its kind: get one ready. What never began gives way.
  $effect(() => { L.stands; if (on && !L.v) want(kind).catch(fail); });
  $effect(() => { if (on && v && (!v.begun || over(v)) && v.kind !== kind) untrack(() => start(kind)); });

  // The tab closed: what never began, or is over, needs no engine any more.
  onMount(() => () => { if (L.v?.kind === kind && (!L.v.begun || over(L.v))) leave(); });

  let t = $derived(shell.tabs.find(t => t.id === id));
  let word = $derived(!v || v.kind !== kind || !v.begun ? NAMES[kind] : over(v) ? v.title || (kind === "record" ? "Recorded" : "It is over")
    : `${v.kind === "record" ? (paused(v) ? "Paused" : "Recording") : v.kind === "rehearse" ? "Rehearsal" : v.state.brb ? "Break" : v.live_since ? "Live" : "Going live"} ${v.live_since || v.kind === "record" ? clock(v.state.brb ? since(v.state.brb_starts.at(-1)) : length(v)) : ""}`);
  $effect(() => { if (t && t.title !== word) t.title = word; });
  $effect(() => { if (t) t.dot = v?.begun && v.kind === kind && !over(v) ? { live: "var(--red)", record: "var(--marigold)", rehearse: "var(--sky)" }[kind] : null; });

  async function begin() {
    if (kind !== "record") return tell(already(v) ? "begin" : "go_live");
    for (count = v.record.countdown_s; count > 0; count--) { await new Promise(r => setTimeout(r, 1000)); if (count === null) return; }
    count = null; tell("begin");
  }
  let failed = $derived(L.stands.failed ?? ""), sign = $derived(/sign|auth|token|invalid_grant|client_secret|keyring/i.test(failed));
</script>

{#if count}
  <button class="count" onclick={() => (count = null)} aria-label="Stop the countdown"><span class="ring"><Ring size={1000} /></span></button>
  <div class="over"><b>{count}</b><div><h2>Look at the camera</h2><p>{v?.obs.devices.find(d => !d.video)?.name.replace(/^Microphone \((.*)\)$/, "$1") ?? ""}</p>
    <span><button onclick={() => (count = 0)}><Icon name="rec" size={18} />Start now</button><button onclick={() => (count = null)}><Icon name="close" size={18} />Not yet</button></span></div></div>
{:else if other}
  <div class="alone"><h1>{v.kind === "record" ? "A recording" : v.kind === "rehearse" ? "A rehearsal" : "A stream"} is going on</h1><p>One at a time. {v.title}</p><button class="btn big next" onclick={() => go(v.kind)}>Go to it</button></div>
{:else if v && v.kind === kind}
  {#if !v.begun}<Ready {on} {kind} {begin} />
  {:else if over(v)}<Over {kind} />
  {:else if kind === "record"}<Recording {on} />
  {:else}<OnAir {on} />{/if}
{:else if L.stands.waiting}
  <div class="alone"><h1>No stream is set up yet</h1><p>Make one in YouTube Studio: a name, a picture and who may watch. It shows up here by itself.</p>
    <button class="btn big next" onclick={() => window.open(L.stands.waiting)}><Icon name="out" size={18} />Open YouTube Studio</button>
    <form onsubmit={e => { e.preventDefault(); if (link.trim()) start("live", { link: link.trim() }); }}><input class="txt" placeholder="Or paste its link" aria-label="Link of the stream" bind:value={link}><button class="btn raised bare" disabled={!link.trim()}>Use it</button></form>
    <AskObs {on} text="A stream goes out through OBS. Have it open by the time yours is set up." /></div>
{:else if failed}
  {#if sign && kind === "live"}<SignIn done={() => start("live")} />
  {:else}<div class="alone"><h1>It could not get ready</h1><p>{failed}</p><button class="btn big next" onclick={() => start(kind)}><Icon name="redo" size={18} />Try again</button></div>{/if}
{:else}
  <div class="alone"><span class="wait"><Ring size={64} /></span><p>{kind === "live" ? "Asking YouTube" : "Getting ready"}</p></div>
{/if}

<style>
  .alone { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; text-align: center; padding: 40px; } .alone h1 { font-size: 44px; font-weight: 800; } .alone p { color: var(--dim); font-size: 17px; max-width: 520px; margin-bottom: 18px; user-select: text; overflow-wrap: anywhere; }
  form { display: flex; gap: 8px; margin-top: 18px; } input { width: 320px; }
  .wait { color: var(--raised); animation: turn 1.6s linear infinite; } @keyframes turn { to { transform: rotate(360deg); } }
  .count { position: fixed; inset: 44px 0 0; background: var(--marigold); overflow: hidden; } .ring { position: absolute; right: -160px; top: -120px; color: var(--marigold-ring); }
  .over { position: fixed; inset: 44px 0 0; display: flex; align-items: center; gap: 110px; padding-left: 7vw; color: var(--on-marigold); pointer-events: none; } .over b { font: 800 min(560px, 70vh)/.8 var(--head); min-width: 24vw; } .over h2 { font-size: 34px; } .over p { font-size: 17px; font-weight: 600; margin: 6px 0 26px; }
  .over span { display: flex; gap: 8px; pointer-events: auto; } .over button { height: 58px; padding: 0 24px 0 20px; border-radius: 19px; background: var(--on-marigold); color: var(--marigold); font-size: 17px; font-weight: 600; display: flex; align-items: center; gap: 10px; }
</style>
