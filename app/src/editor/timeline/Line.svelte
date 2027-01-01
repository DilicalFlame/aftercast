<script>
  // How loud a sound is over its time, as a line on its clip: +12 dB at the top, -40 at the
  // bottom. With the clip in hand a click on it adds a point, a point is pulled, Shift pulls the
  // stretch between two. What goes down while you speak lies under it, faintly.
  import { app } from "../core.svelte.js";
  import { change, choose, dB, gainOf, live, picked, tlx } from "../seq.svelte.js";
  import { nearest, put, value, withLine } from "../seq/keys.js";
  import { ducks } from "../audio/lines.js";
  let { clip: c, per, w } = $props();

  const TOP = 12, LOW = -40, Y = d => 100 - ((Math.max(LOW, Math.min(TOP, d)) - LOW) / (TOP - LOW)) * 100;
  let own = $derived(c.keys?.gain), hand = $derived(picked().includes(c.id)), base = $derived(dB(c.gain ?? 1)), said = $state(null);
  // Straight between points; a bend in a few steps.
  const fine = list => list.flatMap((p, i) => (p[2] && p[2] !== "linear" && i ? Array.from({ length: 6 }, (_, k) => { const t = list[i - 1][0] + ((p[0] - list[i - 1][0]) * (k + 1)) / 6; return [t, value(list, t)]; }) : [p]));
  const path = list => fine(list).map(([t, v], i) => `${i ? "L" : "M"}${(t / per).toFixed(1)} ${Y(v).toFixed(1)}`).join("");
  let line = $derived(own ? path([[0, value(own, 0)], ...own.filter(p => p[0] > 0 && p[0] < w * per), [w * per, value(own, w * per)]]) : `M0 ${Y(base)}L${w} ${Y(base)}`);
  let down = $derived((app.P, c.duck) ? path(ducks(c).map(p => [p[0], p[1] + (own ? value(own, p[0]) : base), p[2]])) : "");
  const set = (points, how) => change(c.id, x => { x.keys = withLine(x.keys, "gain", points); if (!x.keys) delete x.keys; }, how);

  function pull(e) {
    if (e.button) return; e.stopPropagation(); e.preventDefault(); if (!hand) choose(c.id);
    const box = e.currentTarget.closest(".clip").getBoundingClientRect(), x0 = e.clientX, y0 = e.clientY, t0 = (x0 - box.left) * per, was = own ?? [], keep = live(set), loud = live((d, how) => change(c.id, x => { x.gain = gainOf(d); if (x.gain === 1) delete x.gain; }, how));
    const at = ev => ((y0 - ev.clientY) / (box.height - 6)) * (TOP - LOW), fit = v => Math.round(Math.max(LOW, Math.min(TOP, v)) * 2) / 2;
    const i = nearest(was, t0, 7 * per), next = was.findIndex(p => p[0] > t0); let what = null, moved = false; tlx.point = null;
    const move = ev => {
      if (!moved && Math.abs(ev.clientY - y0) + Math.abs(ev.clientX - x0) < 3) return; moved = true; const d = at(ev);
      if (!was.length) { const v = fit(base + d); said = v; what = () => loud.onchange(v); return loud.ontry(v); } // without points all of it
      let list;
      if (e.shiftKey) { const both = [next - 1, next < 0 ? was.length - 1 : next]; list = was.map((p, k) => (both.includes(k) ? [p[0], fit(p[1] + d), ...p.slice(2)] : p)); said = list[both[1]]?.[1]; }
      else if (i >= 0) { const lo = was[i - 1]?.[0] ?? 0, hi = was[i + 1]?.[0] ?? w * per, t = Math.max(lo + 0.01, Math.min(hi - 0.01, was[i][0] + (ev.clientX - x0) * per)); said = fit(was[i][1] + d); list = was.map((p, k) => (k === i ? [+t.toFixed(3), said, ...p.slice(2)] : p)); }
      else { said = fit(value(was, t0) + d); list = put(was, t0, said, 7 * per); }
      what = () => keep.onchange(list); keep.ontry(list);
    };
    const up = () => {
      removeEventListener("pointermove", move); said = null;
      if (moved) what?.(); else if (i < 0) set(put(was, t0, value(was, t0) ?? base, 7 * per));
      const list = app.Q.seq.clips.find(x => x.id === c.id)?.keys?.gain, k = e.shiftKey ? -1 : nearest(list, moved && i >= 0 ? list?.[i]?.[0] : t0, 7 * per); if (k >= 0) tlx.point = { id: c.id, at: list[k][0] };
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
</script>

{#if down || own || hand}
  <svg viewBox="0 0 {Math.max(1, w)} 100" preserveAspectRatio="none" class:hand>
    {#if down}<path class="down" d={down} />{/if}<path d={line} />
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    {#if hand}<path class="grip" d={line} onpointerdown={pull}><title>{own ? "Click for a point, pull it. With Shift, the stretch between two" : `${base} dB. Pull it, or click for a point`}</title></path>{/if}
  </svg>
  {#if own}{#each own as p (p[0])}{#if p[0] >= 0 && p[0] / per <= w}<!-- svelte-ignore a11y_no_static_element_interactions --><i class:hand class:at={tlx.point?.id === c.id && tlx.point.at === p[0]} style:left="{p[0] / per}px" style:top="{Y(p[1])}%" title="{p[1]} dB. Pull it. Delete takes it away" onpointerdown={e => hand && pull(e)}></i>{/if}{/each}{/if}
  {#if said != null}<b>{said > 0 ? "+" : ""}{said} dB</b>{/if}
{/if}

<style>
  svg { position: absolute; left: 0; top: 3px; width: 100%; height: calc(100% - 6px); overflow: visible; pointer-events: none; z-index: 1; }
  path { fill: none; stroke: var(--marigold); stroke-width: 1.5; vector-effect: non-scaling-stroke; opacity: .7; } .hand path { opacity: 1; stroke-width: 2; } .down, .hand .down { stroke: var(--faint); opacity: .8; stroke-width: 1.5; } .hand .grip { stroke: transparent; stroke-width: 9; pointer-events: stroke; cursor: ns-resize; }
  i { position: absolute; width: 7px; height: 7px; margin: 0 0 0 -3.5px; translate: 0 calc(-50% + 1px); border-radius: 50%; background: var(--marigold); z-index: 2; pointer-events: none; } i.hand { pointer-events: auto; cursor: move; } i.hand::before { content: ""; position: absolute; inset: -5px; } i.at { outline: 2px solid var(--text); }
  b { position: absolute; right: 8px; top: 50%; translate: 0 -50%; font-size: 13px; background: var(--ink); padding: 1px 7px; border-radius: 7px; z-index: 3; }
</style>
