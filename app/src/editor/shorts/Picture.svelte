<script>
  // The picture of a short: the recording, what is taken from it, and the upright frame it makes.
  import { app, ui, audio, clock } from "../core.svelte.js";
  import { colours, pts, view, moving } from "../layers.js";
  import Burn from "../Burn.svelte";
  import { W, H } from "./framing.svelte.js";
  // animating: a place that is dragged is the place at the key in hand.
  let { short, play, frame, animating } = $props();
  let V = $derived(app.V), P = $derived(app.P), sel = $derived(short.sel), up = $derived(frame.up), layers = $derived(frame.layers);
  let making = $derived(app.job?.running && app.job.kind === "preview" ? Math.round(app.job.fraction * 100) : -1);
  const pct = r => `left:${r.x * 100}%;top:${r.y * 100}%;width:${r.w * 100}%;height:${r.h * 100}%`;
</script>

{#snippet corners(k, which)}{#each ["nw", "ne", "sw", "se"] as c}<!-- svelte-ignore a11y_no_static_element_interactions --><i class={c} onpointerdown={e => frame.grab(e, k, which, c)}></i>{/each}{/snippet}

<div class="shown" class:two={!!up}>
  <div class="from">
    {#if V.picture}<div class="chips dark">
      <button aria-pressed={frame.moves && !frame.layered} onclick={() => frame.choose("part")}>A part</button>
      <button aria-pressed={!!up?.fit && !frame.layered} title="The whole picture, small, over a blur of itself" onclick={() => frame.choose("all")}>All of it</button>
      <button aria-pressed={frame.layered} title="Parts of the picture placed in the frame: the screen above and you below, say" onclick={() => frame.choose("layers")}>Layers</button>
      <button aria-pressed={!up} title="As wide as the recording" onclick={() => frame.choose("wide")}>Wide</button>
    </div>{/if}
    {#if frame.moves}<p class="tip">{frame.layered ? "Drag what is taken from the picture" : "Drag the frame onto what matters"}</p>{/if}
    <div class="fitted">
    <!-- svelte-ignore a11y_media_has_caption -->
    <div class="vframe" style:--tint={colours(sel?.item.grade) || "none"} style:--aspect={V.picture ? (V.aspect ?? 16 / 9) : 16 / 9}>
      {#each [0, 1] as i}<video muted class:waits={i !== play.front} disablepictureinpicture disableremoteplayback bind:this={play.vids[i]} src={play.src} preload="auto" onclick={play.toggle} onloadedmetadata={() => i === play.front && play.loaded()} onseeking={() => i === play.front && play.seeked()}></video>{/each}
      <audio bind:this={play.snd} src={audio.src} preload="auto"></audio>
      {#if ui.scrub && ui.pic === "ok"}<video class="scrubpic" bind:this={play.sv} src="media/scrub?v={encodeURIComponent(P.name)}" muted preload="auto" disablepictureinpicture disableremoteplayback hidden={!play.scrub}></video>{/if}
      {#if !up && !play.free}<Burn video={sel} save={short.save} at={play.pos} />{/if}
      {#if layers && ui.pic === "ok"}
        {#each layers as l, k}{@const Q = pts(l)}
          {#each k === frame.ly ? Q : Q.slice(0, 1) as p, i}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="lay" class:away={!frame.here(l)} class:on={k === frame.ly && i === Math.min(frame.kp, Q.length - 1)} class:end={i > 0} style={pct(p.r)} title="What is taken from the picture{Q.length > 1 ? (i ? " at " + clock(p.at * play.len, 1) : " as the stretch begins") : ""}" onpointerdown={e => frame.grab(e, k, i)}>
              {#if !frame.single}<small>{l.name || "part"}</small>{@render corners(k, i)}{/if}</div>
          {/each}
          {#if k === frame.ly && moving(l)}<i class="lay ghost" style={pct(view(l, play.prog).r)}></i>{/if}
        {/each}
      {:else if frame.moves && ui.pic === "ok"}
        <i class="shade" style:left="0" style:width="{frame.left}%"></i><i class="shade" style:left="{frame.left + frame.win}%" style:right="0"></i>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="window" title="What the upright video shows" style:left="{frame.left}%" style:width="{frame.win}%" onpointerdown={e => { e.currentTarget.setPointerCapture(e.pointerId); frame.slide(e); }} onpointermove={e => e.buttons && frame.slide(e)} onpointerup={() => frame.slid()}></div>
      {/if}
      {#if ui.pic === "making"}<div class="wait">Getting the picture ready{app.job?.kind === "picture" && app.job.fraction ? " " + Math.round(app.job.fraction * 100) + "%" : ""}</div>{/if}
    </div></div>
    {#if P.videos_draft}<p class="tip">{making >= 0 ? `Updating the small preview, ${making}%` : "A small preview. An export is full size."}</p>{/if}
  </div>
  {#if up}
    <div class="upframe">
      <canvas style:filter={colours(sel?.item.grade) || null} bind:this={frame.cv} width={W} height={H} onpointerdown={e => frame.pan(e)}></canvas>
      {#if !play.free}<Burn video={sel} save={short.save} at={play.pos} upright />{/if}
      {#each layers ?? [] as l, k}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="lay" class:whole={frame.single} class:away={!frame.here(l)} class:on={k === frame.ly && !frame.single} style={pct(k === frame.ly && animating ? pts(l)[Math.min(frame.kp, pts(l).length - 1)].to : view(l, play.prog).to)} title={frame.single ? "Drag the picture to choose what shows" : `${l.name || "part"}: its place in the video`} onpointerdown={e => (frame.single ? frame.grab(e, k, animating ? Math.min(frame.kp, pts(l).length - 1) : 0, undefined, true) : frame.grab(e, k, "to"))}>{#if !frame.single}{@render corners(k, "to")}{/if}</div>
      {/each}
    </div>
  {/if}
</div>

<style>
  small { color: var(--dim); font-size: 14.5px; }
  .shown { border-radius: 24px; background: #101011; color: #f6f5f2; padding: 14px 18px; display: grid; min-height: 0; grid: minmax(0, 1fr) / minmax(0, 1fr); gap: 32px; } .shown.two { grid-template-columns: minmax(0, 1fr) auto; padding-right: 32px; }
  .from { display: flex; flex-direction: column; min-height: 0; min-width: 0; } .chips.dark button { color: #b5b4b0; } .chips.dark [aria-pressed="true"] { background: #f6f5f2; color: #101011; } .tip { color: var(--dim); font-size: 14.5px; margin: 8px 2px; }
  .shown .tip { color: #a3a29e; } .fitted { flex: 1; min-height: 0; display: grid; place-items: start; container-type: size; } .shown:not(.two) .fitted { place-items: center; margin-top: 10px; }
  .vframe { position: relative; width: min(100cqw, 100cqh * var(--aspect)); aspect-ratio: var(--aspect); } .vframe video { filter: var(--tint); width: 100%; height: 100%; display: block; border-radius: 14px; }
  .vframe .waits { position: absolute; inset: 0; opacity: 0; pointer-events: none; } .vframe .scrubpic { position: absolute; inset: 0; pointer-events: none; } .vframe [hidden] { display: none; }
  .shade { position: absolute; top: 0; bottom: 0; background: rgb(0 0 0 / .6); pointer-events: none; } .window { position: absolute; top: 0; bottom: 0; border: 4px solid var(--marigold); border-radius: 8px; cursor: ew-resize; touch-action: none; }
  .wait { position: absolute; inset: 0; display: grid; place-items: center; color: #a3a29e; } .upframe { position: relative; height: 100%; min-height: 0; aspect-ratio: 9/16; border-radius: 22px; overflow: hidden; background: #000; }
  .upframe canvas { width: 100%; height: 100%; display: block; cursor: grab; } .lay { position: absolute; border: 2px solid rgb(255 255 255 / .6); border-radius: 6px; cursor: move; touch-action: none; } .lay.on { border: 3px solid var(--marigold); z-index: 1; }
  .lay.whole { border-color: transparent; cursor: grab; } .lay.end { border-style: dashed; } .lay.ghost { border: 2px dotted #fff; pointer-events: none; } .lay.away { display: none; }
  .lay small { position: absolute; left: 7px; top: 4px; color: #fff; text-shadow: 0 0 4px #000; font-size: 13px; pointer-events: none; }
  .lay i { position: absolute; width: 14px; height: 14px; border-radius: 50%; background: #fff; border: 3px solid var(--marigold); display: none; } .lay.on i { display: block; } .nw { left: -8px; top: -8px; cursor: nwse-resize; }
  .se { right: -8px; bottom: -8px; cursor: nwse-resize; } .ne { right: -8px; top: -8px; cursor: nesw-resize; } .sw { left: -8px; bottom: -8px; cursor: nesw-resize; }
</style>
