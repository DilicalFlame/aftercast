<script>
  // The version, and a newer one when there is.
  import { size } from "../lib/projects.js";
  import { U, look, again, install } from "../shell/update.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  let v = $derived(U.v), coming = $derived(v?.next && !v.ready && !v.failed);
  look();
  $effect(() => { const t = setInterval(look, v?.looking || coming ? 700 : 5000); return () => clearInterval(t); });
  const notes = n => `https://github.com/DilicalFlame/aftercast/releases/tag/v${n}`;
  function when(s) { const d = new Date(s * 1000), t = d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }); return d.toDateString() === new Date().toDateString() ? `today at ${t}` : d.toLocaleDateString("en-GB", { day: "numeric", month: "long" }); }
</script>

{#if v}
  <section class:ready={v.ready}>
    <Ring size={300} />
    <div>
      <h2>{v.ready ? `Aftercast ${v.next} is ready` : coming ? `Aftercast ${v.next} is coming` : `Aftercast ${v.version}`}</h2>
      <p>{#if v.ready}{v.held ? `${v.held}. Update when it is done.` : `You have ${v.version}. It takes a minute and keeps everything.`}
        {:else if coming}{v.size ? `${size(v.got)} of ${size(v.size)}. You can go on.` : "You can go on."}
        {:else if v.failed}Looking for a newer one did not work. Is this computer online?
        {:else if v.looking}Looking for a newer one
        {:else if !v.installed}Built by hand, so it is updated by hand.
        {:else}{v.looked ? `The newest there is, looked up ${when(v.looked)}.` : "Not looked for a newer one yet."}{/if}
        {#if v.ready || coming}<a href={notes(v.next)} target="_blank" rel="noreferrer">What is new</a>{/if}</p>
    </div>
    {#if v.ready}<button disabled={!!v.held || U.going} onclick={install}><Icon name="down2" size={17} />{U.going ? "One moment" : "Update"}</button>
    {:else if v.installed && !coming}<button disabled={v.looking} onclick={again}><Icon name="redo" size={17} />Look now</button>{/if}
    {#if coming && v.size}<i style:width="{(v.got / v.size) * 100}%"></i>{/if}
  </section>
{/if}

<style>
  section { position: relative; overflow: hidden; border-radius: 26px; min-height: 142px; padding: 26px 24px 26px 28px; display: flex; align-items: center; margin-bottom: 16px; background: var(--panel); }
  section > :global(svg) { position: absolute; right: 20px; top: -40px; color: var(--raised); } div { flex: 1; position: relative; } h2 { font-size: 32px; font-weight: 800; } p { font-size: 16px; font-weight: 500; margin-top: 8px; } a { color: inherit; margin-left: 6px; text-decoration: underline; text-underline-offset: 3px; }
  .ready { background: var(--marigold); color: var(--on-marigold); } .ready > :global(svg) { color: var(--marigold-ring); }
  button { position: relative; height: 44px; padding: 0 17px; border-radius: 14px; font-weight: 600; display: flex; align-items: center; gap: 8px; background: var(--raised); } .ready button { background: var(--on-marigold); color: var(--marigold); } button:disabled { opacity: .6; }
  i { position: absolute; left: 0; bottom: 0; height: 4px; background: var(--marigold); }
</style>
