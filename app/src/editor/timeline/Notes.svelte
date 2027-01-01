<script>
  // What lies on the timeline besides clips: in and out on the ruler, the markers, and the
  // places where the voice waits.
  import { tick } from "svelte";
  import { hint } from "../../ui/actions.svelte.js";
  import { app, ax, clock, openPanel, pickOn, seekTo, setHalf, setPick, tl, ui, un, waits } from "../core.svelte.js";
  import { byTime, dropMarker, PAINT, recAt, setMarker, setWait } from "../seq.svelte.js";
  import { menu } from "../pop.js";
  // `X`: a second of the recording in pixels; `per`: seconds a pixel; `voice`: its row.
  let { X, per, W, voice } = $props();
  const Xe = e => X(0) + (e - ax(0)) / per; // the same for a second of the video

  // What is dragged, followed until it is let go: `go` hears the seconds, `end` whether it moved.
  function drag(e, go, end) {
    if (e.button) return; e.preventDefault(); e.stopPropagation(); tl.hold = Infinity;
    const x0 = e.clientX; let moved = false;
    const move = ev => { if (!moved && Math.abs(ev.clientX - x0) < 3) return; moved = true; go((ev.clientX - x0) * per); };
    const up = () => { removeEventListener("pointermove", move); tl.hold = performance.now() + 1500; end(moved); };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }

  /* ---- in and out ---- */
  let ends = $derived(pickOn() ? ui.pick : ui.half ? [ui.half.at] : []);
  function grip(e, i) {
    const was = ax(ends[i]);
    drag(e, d => { const t = un(Math.max(0, was + d)); if (ui.half) setHalf(ui.half.end, t); else { const p = [...ui.pick]; p[i] = i ? Math.max(t, p[0] + 0.05) : Math.min(t, p[1] - 0.05); setPick(...p); } }, () => {});
  }

  /* ---- markers ---- */
  let moving = $state(null), box = $state(), notes = $derived.by(() => { X; return byTime().filter(x => !x.m.clip); });
  const grab = (e, x) => drag(e, d => (moving = { id: x.m.id, at: Math.max(0, x.at + d) }), moved => { const m = moving; moving = null; if (moved) setMarker(x.m.id, { at: m.at }); else seekTo(recAt(x.at)); });
  const more = (e, x) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Write on it", () => (ui.note = x.m.id)], "-", ...Object.keys(PAINT).map(c => [c[0].toUpperCase() + c.slice(1), () => setMarker(x.m.id, { colour: c }), null, (x.m.colour || "yellow") === c]), "-", ["Show them all", () => openPanel("markers")], ["Remove", () => dropMarker(x.m.id)]]); };
  let noted = $derived(ui.note && byTime().find(x => x.m.id === ui.note));
  $effect(() => { if (noted) tick().then(() => box?.focus()); });
  function wrote(e) { const x = noted; ui.note = ""; if (x && e.target.value.trim() !== (x.m.words ?? "")) setMarker(x.m.id, { words: e.target.value }); }

  /* ---- where the voice waits ---- */
  let pulled = $state(null); // { a, by, left }, while one is made longer or shorter
  let rests = $derived.by(() => { X; return ui.original ? [] : app.P.plan.filter(waits).map(s => ({ a: ax(s.start), len: (s.end - s.start) / s.speed })); });
  const pull = (e, r, left) => drag(e, d => (pulled = { a: r.a, by: Math.max(-r.len, left ? -d : d), left }), moved => { const p = pulled; pulled = null; if (moved) { const len = r.len + p.by; setWait(r.a, len < 0.1 ? null : len); } });
  const rest = (e, r) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Go on without waiting", () => setWait(r.a, null)], "-", ...[1, 2, 5].map(n => [`Wait ${n} s`, () => setWait(r.a, n), null, Math.abs(r.len - n) < 0.01])]); };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="notes">
  {#if pickOn()}<i class="span" style:left="{X(ui.pick[0])}px" style:width="{X(ui.pick[1]) - X(ui.pick[0])}px"></i>{/if}
  {#each ends as s, i (i)}
    {@const out = ui.half ? ui.half.end : i}
    <i class="grip" class:out style:left="{X(s) - (out ? 9 : 0)}px" title="{out ? "Out" : "In"}, {clock(ax(s), 1)}. Drag it{hint(out ? "to-here" : "from-here")}" onpointerdown={e => grip(e, i)}></i>
  {/each}
  {#each notes as x (x.m.id)}
    {@const at = moving?.id === x.m.id ? moving.at : x.at}
    {@const left = Xe(at)}
    {#if left > -8 && left < W + 8}<button class="flag" class:at={ui.note === x.m.id} style:left="{left - 7}px" style:--c={PAINT[x.m.colour || "yellow"]} title="{x.m.words || "A marker"}  {clock(at, 1)}" aria-label={x.m.words || "A marker"}
      onpointerdown={e => grab(e, x)} ondblclick={e => { e.stopPropagation(); ui.note = x.m.id; }} oncontextmenu={e => more(e, x)}>{#if x.m.len}<i style:width="{x.m.len / per}px"></i>{/if}</button>{/if}
  {/each}
  {#each rests as r (r.a)}
    {@const by = pulled?.a === r.a ? pulled.by : 0}
    {@const x = Xe(r.a) - (pulled?.left ? by / per : 0)}
    {@const w = (r.len + by) / per}
    {#if x + w > 0 && x < W && w > 1}
      <div class="rest" style:left="{x}px" style:width="{w}px" style:top="{voice.top + 2}px" style:height="{voice.h - 6}px" title="The voice waits {r.len.toFixed(1)} s. Drag an end, or right click" oncontextmenu={e => rest(e, r)} onpointerdown={e => { if (!e.button) { e.stopPropagation(); const b = e.currentTarget.getBoundingClientRect(); seekTo(un(r.a + (e.clientX - b.left) * per)); } }}>
        <i onpointerdown={e => pull(e, r, true)}></i>{#if w > 64}<span>Waits {(r.len + by).toFixed(1)} s</span>{/if}<i class="r" onpointerdown={e => pull(e, r, false)}></i></div>
    {/if}
  {/each}
  {#if noted}{#key ui.note}<input class="txt" bind:this={box} style:left="{Math.max(6, Math.min(W - 270, Xe(noted.at) - 20))}px" placeholder="What is here" aria-label="What is here" value={noted.m.words ?? ""} maxlength="400" onpointerdown={e => e.stopPropagation()} onblur={wrote} onkeydown={e => { if (e.key === "Enter") e.target.blur(); if (e.key === "Escape") { e.target.value = noted.m.words ?? ""; e.target.blur(); } }}>{/key}{/if}
</div>

<style>
  .notes { position: absolute; inset: 0; pointer-events: none; z-index: 4; overflow: hidden; } .notes > :global(*) { pointer-events: auto; }
  .span { position: absolute; top: 23px; height: 5px; background: var(--marigold); opacity: .45; pointer-events: none; }
  .grip { position: absolute; top: 16px; width: 9px; height: 12px; cursor: ew-resize; touch-action: none; border: solid var(--marigold); border-width: 2px 0 2px 3px; } .grip.out { border-width: 2px 3px 2px 0; }
  .flag { position: absolute; top: 15px; width: 14px; height: 14px; touch-action: none; cursor: grab; } .flag::before { content: ""; position: absolute; inset: 1px 2px 0; background: var(--c); clip-path: polygon(0 0, 100% 0, 100% 62%, 50% 100%, 0 62%); }
  .flag.at::before, .flag:focus-visible::before { inset: 0 1px 0; } .flag i { position: absolute; left: 7px; top: 9px; height: 3px; background: var(--c); opacity: .6; pointer-events: none; }
  .rest { position: absolute; border-radius: 9px; display: grid; place-items: center; overflow: hidden; color: var(--dim); font-size: 13px; font-weight: 500; white-space: nowrap; background: repeating-linear-gradient(-45deg, var(--panel) 0 7px, var(--raised) 7px 14px); cursor: pointer; }
  .rest span { padding: 1px 8px; border-radius: 7px; background: var(--ink); }
  .rest i { position: absolute; left: 0; top: 0; bottom: 0; width: 7px; cursor: ew-resize; touch-action: none; } .rest i.r { left: auto; right: 0; } .rest:hover i { background: var(--dim); }
  input { position: absolute; z-index: 9; top: 34px; width: 264px; height: 36px; box-shadow: 0 10px 34px #0009; }
</style>
