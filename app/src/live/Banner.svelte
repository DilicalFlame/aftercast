<script>
  // The block of colour on top: how long it has been, what it is called, and how it goes.
  import { api } from "../lib/api.js";
  import { seriesOf, size, tint } from "../lib/projects.js";
  import { clock } from "../lib/time.js";
  import Ring from "../ui/Ring.svelte";
  import Rename from "../ui/Rename.svelte";
  import { L, length, paused, recording, since, tell } from "./live.svelte.js";
  let v = $derived(L.v), H = $state.raw(null), naming = $state(false);
  api("/api/projects").then(got => (H = got), () => {});
  let colour = $derived(seriesOf(H).get(v.series.slug)?.colour);
  let rest = $derived(v.kind === "record" && paused(v)); // since when it is paused
  let stopped = $derived(rest ? v.log.findLast(e => e.type === "obs.record" && e.data.state === "paused")?.t : null);
  let word = $derived(v.kind === "record" ? (rest ? `Paused for ${clock(since(stopped))}` : "Recording") : v.kind === "rehearse" ? "Rehearsing"
    : !v.live_since ? "Going live" : v.ending_at ? "Live, the ending is playing" : v.state.privacy ? "Live, your screen is hidden" : v.state.brb ? "Live, on a break" : v.starting_since ? "Live, Starting soon is showing" : "Live");
  let typing = $derived(v.typing.slice(-12)), most = $derived(Math.max(60, ...typing));
  const HEALTH = { good: "Good", ok: "Good", bad: "Weak", noData: "Nothing yet" };
  let facts = $derived(v.kind === "record" ? [
    ["File", v.rec ? size(v.rec.bytes) : "Asking"], ["Room left", v.rec ? size(v.rec.disk_mb * 2 ** 20) : "Asking"],
    ["Lost frames", v.rec?.dropped ? v.rec.dropped.toLocaleString("en-IN") : "None", "Frames OBS had no time to make"],
  ] : [
    ["Watching", v.kind === "rehearse" ? "Pretend" : v.viewers?.toLocaleString("en-IN") ?? "Not told"],
    ["Delay", `${v.latency.s.toFixed(1)} s`, "How far behind viewers are"], ["typing"],
    ["Your copy", recording(v) ? (paused(v) ? "Paused" : "Safe") : "Not kept", recording(v) ? "OBS is recording it on this computer" : "OBS is not recording"],
    ["YouTube", v.kind === "rehearse" ? "Not used" : HEALTH[v.youtube?.health] ?? "Asking", v.youtube?.issues?.join("\n")],
  ]);
</script>

<header class={v.kind} class:rest>
  <span class="ring"><Ring size={250} /></span>
  <div class="time"><span><i></i>{word}</span><b>{v.kind === "live" && !v.live_since ? "0:00" : clock(length(v))}</b></div>
  <div class="what">{#if naming}<h1><Rename value={v.title} done={t => { naming = false; if (t) tell("title", { title: t }); }} /></h1>{:else}<h1><button title="Change the name" onclick={() => (naming = true)}>{v.kind === "rehearse" ? "Only you can see this" : v.title || "No name yet"}</button></h1>{/if}
    <span class="of" style={tint(colour)}><b>#{v.episode}</b>{v.series.name}</span></div>
  <dl>
    {#each v.kind === "record" ? [...facts, ["typing"]] : facts as [name, value, why]}
      {#if name === "typing"}{#if v.keys !== "off"}<div title="Keys you typed, minute by minute"><dt>Typing</dt><dd class="keys">{#each typing as n}<i style:height="{4 + (n / most) * 18}px"></i>{:else}<i style:height="4px"></i>{/each}</dd></div>{/if}
      {:else}<div title={why}><dt>{name}</dt><dd>{value}</dd></div>{/if}
    {/each}
  </dl>
</header>

<style>
  header { position: relative; overflow: hidden; flex: none; height: 112px; border-radius: 28px; display: flex; align-items: center; gap: 40px; padding: 0 28px 2px 26px; background: var(--red); color: var(--on-red); --ring: var(--red-ring); }
  .record { background: var(--marigold); color: var(--on-marigold); --ring: var(--marigold-ring); } .rehearse { background: var(--sky); color: var(--on-sky); --ring: var(--sky-ring); }
  .rest { background: var(--raised); color: var(--text); --ring: var(--hover); } .rest .time i { background: var(--marigold); }
  .ring { position: absolute; left: 36%; top: -68px; color: var(--ring); } header > :not(.ring) { position: relative; }
  .time { min-width: 210px; } .time span { display: flex; align-items: center; gap: 9px; font-weight: 600; white-space: nowrap; } .time i { width: 10px; height: 10px; border-radius: 50%; background: currentColor; }
  .time b { font: 800 50px/50px var(--head); letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
  .what { flex: 1; min-width: 0; } h1 { font-size: 25px; } h1 button { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: left; border-radius: 8px; line-height: 1.2; }
  .of { display: inline-flex; align-items: center; gap: 10px; height: 30px; padding: 0 14px 0 5px; margin-top: 8px; border-radius: 15px; background: #161617; color: #f6f5f2; font-size: 14px; font-weight: 600; white-space: nowrap; } .of b { background: var(--c); color: var(--on); border-radius: 11px; padding: 2px 9px; font-size: 13px; }
  dl { display: flex; gap: 32px; margin: 0; } dt { font-size: 13.5px; font-weight: 500; } dd { margin: 2px 0 0; font-weight: 700; font-size: 18px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .keys { display: flex; align-items: flex-end; gap: 4px; height: 24px; } .keys i { width: 4px; border-radius: 2px; background: currentColor; }
  @media (max-width: 1240px) { dl { gap: 20px; } header { gap: 24px; } }
</style>
