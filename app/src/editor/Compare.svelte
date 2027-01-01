<script>
  // What Check found, close up, in the picture's place: the two tries, which goes out, and
  // the cut with its two edges to drag.
  import { hint } from "../ui/actions.svelte.js";
  import { app, ui, nr, C, KIND, clock, toEdit, ax, kept, change, start, reviewDo, playSpan, un, total, audio, doSeq } from "./core.svelte.js";
  import { fit, loudest } from "./wave.js";
  import Icon from "../ui/Icon.svelte";

  let P = $derived(app.P), it = $derived(P.items[ui.review]);
  let lines = $derived(it.kind === "mark" ? [] : kept(it.first, it.last)), other = $derived(it.keep ? P.chunks[it.keep - 1] : null);
  let a0 = $derived(lines[0]?.s ?? it.at), b0 = $derived(lines.at(-1)?.e ?? it.at + 1);
  let moved = $state(null); // the edges, once dragged: [from, to]
  $effect(() => { it?.key; moved = null; });
  let edge = $derived(moved ?? [a0, b0]);
  const TITLE = { retake: "You said this twice", false_start: "A false start", cue: "Only a cue word", mumble: "Hard to hear", slow: "Said slowly", mark: "You marked this" };
  const go = d => { ui.review = (ui.review + d + P.items.length) % P.items.length; reviewDo("show", P.items[ui.review]); };
  const cut = () => (moved ? change("api/cut", { ranges: [moved], why: KIND[it.kind][2], kind: "cut" }) : reviewDo("cut", it));
  const cutOther = () => change("api/cut", { chunks: [[it.keep, it.keep]], why: KIND[it.kind][2] });
  const hear = () => playSpan(un(Math.max(0, ax(edge[0]) - 1.5)), un(Math.min(total(), ax(edge[1]) + 1.8)), { hole: edge });
  let from = $derived(a0 - Math.max(1.5, (b0 - a0) * 0.35)), to = $derived(b0 + Math.max(1.5, (b0 - a0) * 0.5));
  const X = t => ((t - from) / (to - from)) * 100;
  let words = $derived(P.chunks.filter(c => c.e > from && c.s < to && !c.noise).flatMap(c => c.w.map(w => [w[0], (w[1] + w[2]) / 2])).filter(w => w[1] > from && w[1] < to));

  const bars = (cv, get) => { // the sound between two seconds, its cut part dim
    $effect(() => {
      ui.rev; const { a, b, out, dim } = get(); if (!nr.peaks) return;
      const g = fit(cv), w = cv.width, h = cv.height, d = devicePixelRatio || 1, one = 6 * d, per = (b - a) / w;
      for (let x = 0; x < w; x += one) { const s = a + x * per, m = loudest(nr.peaks, s, s + one * per), hh = Math.max(4 * d, m * (h - 4 * d)); g.fillStyle = dim || (out && s >= out[0] && s < out[1]) ? C.faint : C.text; g.beginPath(); g.roundRect(x, (h - hh) / 2, 3 * d, hh, 1.5 * d); g.fill(); }
    });
  };
  let box = $state();
  function drag(e, i) {
    const r = box.getBoundingClientRect(); e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId);
    const el = e.currentTarget, move = ev => { const t = from + ((ev.clientX - r.left) / r.width) * (to - from), n = [...edge]; n[i] = +(i ? Math.min(to, Math.max(n[0] + 0.05, t)) : Math.max(0, from, Math.min(n[1] - 0.05, t))).toFixed(2); moved = n; };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", () => { el.removeEventListener("pointermove", move); hear(); }, { once: true });
  }
  function nudge(e, i) { const d = { ArrowLeft: -0.01, ArrowRight: 0.01 }[e.key]; if (!d) return; e.preventDefault(); e.stopPropagation(); const n = [...edge]; n[i] = +(n[i] + d * (e.shiftKey ? 5 : 1)).toFixed(2); if (n[1] > n[0]) moved = n; }
</script>

<div class="cmp">
  <header><h2>{TITLE[it.kind]}</h2><small>{ui.review + 1} of {P.items.length}</small>
    <button class="tool" aria-label="Back one" title="Back one{hint("check-back")}" onclick={() => go(-1)}><Icon name="left" size={18} /></button><button class="tool" aria-label="Next" title="Next{hint("check-next")}" onclick={() => go(1)}><Icon name="right" size={18} /></button>
    <button class="tool" aria-label="Back to the picture" title="Back to the picture" onclick={() => (ui.compare = false)}><Icon name="close" size={18} /></button></header>
  {#if it.kind === "mark"}
    <div class="try"><button class="play" aria-label="Play it" onclick={() => reviewDo("play", it)}><Icon name="play" /></button>
      <input class="txt" placeholder="A note for yourself" aria-label="Note" value={it.note} onchange={e => doSeq({ do: "marker", id: it.id, words: e.target.value })} onkeydown={e => { if (e.key === "Enter") e.target.blur(); }}></div>
    <span class="grow"></span>
    <footer><button class="btn raised bare" onclick={() => reviewDo("remove", it)}>Take the mark away</button></footer>
  {:else}
    {#snippet attempt(name, a, b, text, stays)}
      <div class="try" class:stays><button class="play" aria-label="Play the {name.toLowerCase()}" onclick={() => playSpan(a - 0.1, b + 0.1, { raw: true })}><Icon name="play" /></button>
        <div class="grow"><small><em>{name}</em> {(b - a).toFixed(1)} s</small><p class="say">{text}</p></div>
        <canvas use:bars={() => ({ a, b, dim: !stays })}></canvas>
        <span class="fate"><Icon name={stays ? "check" : "cut"} size={16} />{stays ? "Stays" : "Goes out"}</span></div>
    {/snippet}
    {@render attempt(other ? "First try" : KIND[it.kind][0], a0, b0, lines.map(c => c.t).join(" "), it.kind === "slow")}
    {#if other}{@render attempt("Second try", other.s, other.e, other.t, true)}{/if}
    {#if it.kind !== "slow"}
      <div class="close"><b>The cut, close up</b><small>{(edge[1] - edge[0]).toFixed(2)} s goes out. Drag the edges.</small></div>
      <div class="wave" bind:this={box}>
        <canvas use:bars={() => ({ a: from, b: to, out: edge })}></canvas>
        <i style:left="{X(edge[0])}%" style:width="{X(edge[1]) - X(edge[0])}%"></i>
        {#each [0, 1] as i}<button style:left="{X(edge[i])}%" aria-label={i ? "Where the cut ends" : "Where the cut starts"} onpointerdown={e => drag(e, i)} onkeydown={e => nudge(e, i)}></button>{/each}
      </div>
      <div class="words say">{#each words as [w, t], i (i)}<span class:out={t >= edge[0] && t < edge[1]} style:left="{X(t)}%">{w}</span>{/each}</div>
    {/if}
    <span class="grow"></span>
    <footer>
      {#if it.kind === "slow"}<button class="btn next" title="C" onclick={() => start("api/split", { chunk: it.first })}><Icon name="split" size={18} />Split it at its pauses</button>
      {:else}<button class="btn next" title="C" onclick={cut}><Icon name="cut" size={18} />{other ? "Cut the first" : "Cut it"}</button>{/if}
      {#if other}<button class="btn raised bare" onclick={cutOther}>Cut the second</button>{/if}
      <button class="btn bare" title="S" onclick={() => reviewDo("skip", it)}>{other ? "Keep both" : "Keep it"}</button>
      <span class="grow"></span>{#if it.kind !== "slow"}<button class="btn raised" onclick={hear}><Icon name="vol" size={18} />Hear it cut</button>{/if}
    </footer>
  {/if}
</div>

<style>
  .cmp { position: absolute; inset: 0; box-shadow: 0 0 0 5px var(--page); z-index: 7; border-radius: 24px; background: var(--panel); padding: 10px 12px 10px; display: flex; flex-direction: column; gap: 6px; overflow: hidden; }
  header { display: flex; align-items: center; gap: 2px; padding-left: 8px; background: none; height: 40px; } h2 { font: 700 25px var(--head); flex: 1; margin: 0; } small { color: var(--dim); font-size: 14px; } header small { margin-right: 8px; }
  .try { display: flex; align-items: center; gap: 16px; border-radius: 18px; background: var(--page); padding: 12px 14px 12px 16px; flex: 0 1 88px; min-height: 58px; } .try.stays { background: var(--raised); } .try p { margin: 1px 0 0; font-size: 18px; color: var(--dim); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.25; } .stays p { color: var(--text); font-weight: 600; } em { font-style: normal; font-weight: 600; } .stays em { color: var(--moss-text); }
  .play { width: 44px; height: 44px; border-radius: 50%; background: var(--raised); display: grid; place-items: center; flex: none; } .stays .play { background: var(--text); color: var(--page); }
  .try canvas { width: 24%; height: 44px; flex: none; }
  .fate { display: flex; align-items: center; gap: 6px; height: 30px; padding: 0 12px; border-radius: 15px; background: var(--raised); font-size: 14px; font-weight: 500; white-space: nowrap; } .stays .fate { background: var(--moss); color: var(--on-moss); font-weight: 600; }
  .close { display: flex; justify-content: space-between; padding: 4px 8px 0; } .close b { font-weight: 600; }
  .wave { position: relative; flex: 0 1 62px; min-height: 40px; border-radius: 12px; background: var(--page); } .wave canvas { position: absolute; inset: 0; width: 100%; height: 100%; }
  .wave i { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--dim) 28%, transparent); pointer-events: none; }
  .wave button { position: absolute; top: 0; bottom: 0; width: 13px; margin-left: -6px; cursor: ew-resize; touch-action: none; background: linear-gradient(var(--marigold), var(--marigold)) center / 3px 100% no-repeat; min-height: 0; } .wave button::after { content: ""; position: absolute; left: 1px; width: 11px; height: 24px; top: calc(50% - 12px); border-radius: 5px; background: var(--marigold); }
  .words { position: relative; height: 20px; overflow: hidden; font-size: 14px; flex: none; } .words span { position: absolute; translate: -50%; white-space: nowrap; } .out { color: var(--faint); }
  footer { display: flex; gap: 6px; } footer .btn { height: 40px; font-size: 15.5px; } .cmp > .grow { flex: 1; }
</style>
