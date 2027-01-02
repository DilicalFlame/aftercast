<script>
  // How large it will be and how long it takes, and a frame of it beside the same as it is: the
  // line between the two follows the pointer.
  import { api, app } from "../core.svelte.js";
  import { bytes, during } from "./ask.js";
  let { id, ask, tell } = $props(); // tell: hears it in words, for beside the button
  let got = $state.raw(null), bad = $state(""), n = $state(0), cut = $state(50), busy = $state(false);
  let asked = $derived(JSON.stringify(ask)), made = $derived(app.Q?.seq); // tried again when the timeline changed
  $effect(() => {
    made; const body = { id, ask: JSON.parse(asked) }; let old = false; busy = true;
    const wait = setTimeout(async () => {
      try { const g = await api("api/exports/guess", body); if (!old) { got = g; bad = ""; n++; } } catch (e) { if (!old) { got = null; bad = String(e.message ?? e).split("\n")[0]; } }
      if (!old) busy = false;
    }, 500);
    return () => { old = true; clearTimeout(wait); };
  });
  $effect(() => tell(ask.tracks || !ask.preset ? "" : bad || (!got ? "Working out its size" : `About ${bytes(got.bytes)}${got.took != null ? `, ready in about ${during(got.took)}` : ""}`), got?.size ? `${got.size.join(" x ")}, by ${got.encoder}` : "", busy));
  const follow = e => { const r = e.currentTarget.getBoundingClientRect(); cut = Math.max(0, Math.min(100, ((e.clientX - r.left) / r.width) * 100)); };
</script>

{#if ask.preset && !ask.tracks}
  {#if got?.look}
    <div class={["two", { tall: got.size && got.size[1] > got.size[0] }]} role="img" aria-label="Left as it is, right as it is exported" onpointermove={follow} onpointerleave={() => (cut = 50)} style:aspect-ratio={got.size?.join("/")}>
      <img src="media/guess/as-exported?v={n}" alt=""><img src="media/guess/as-it-is?v={n}" alt="" style:clip-path="inset(0 {100 - cut}% 0 0)"><i style:left="{cut}%"></i><span>As it is</span><span class="r">Exported</span>
    </div>
  {/if}
{/if}

<style>
  .two { position: relative; width: 100%; border-radius: 14px; overflow: hidden; background: var(--page); margin-bottom: 8px; cursor: ew-resize; } .tall { width: auto; height: 260px; margin-inline: auto; }
  img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; } i { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: #fff; }
  span { position: absolute; left: 8px; bottom: 8px; padding: 1px 8px; border-radius: 8px; background: #000a; color: #fff; font-size: 13px; font-weight: 600; } .r { left: auto; right: 8px; }
</style>
