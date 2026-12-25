<script>
  // Where two stretches meet, close up: the sound around the cut, and the two edges to drag
  // until nothing of the cut word is left. Each change is kept and the join is played, so it
  // is trimmed by ear. A click plays from there; a drag over the sound marks a part of it,
  // which plays round and round and can be made the cut (a click anywhere else lets it go). The wheel moves along the sound, and
  // with Ctrl it zooms, until Fit. Every cut in view has its two edges: the one last touched
  // is the one in hand, which the head names and Play join plays.
  import { untrack } from "svelte";
  import { nr, clock } from "./core.svelte.js";
  let { a, b, lo, hi, hand, joins, source, words, label, kept, said, onchange, onplay, onclose, onseek, onloop } = $props();
  let part = $state(null); // the part marked: it plays round and round
  const PAD = 1.5, STEP = 0.01;
  let win = $state(null); // what the wheel made of the view
  let segs = $derived([win ?? [a - PAD, b + PAD]]); // one stretch of the recording, whole: a wide cut is seen and heard through
  // The view stays where it is while the cut in hand is in it: only a cut out of sight brings its own.
  let seen = null; // the view as it was last drawn
  $effect(() => { hand; untrack(() => { const v = win ?? seen; win = v && a >= v[0] && b <= v[1] ? v : null; }); });
  $effect(() => { seen = segs[0]; });
  function wheel(e) {
    e.preventDefault();
    const box = cv.getBoundingClientRect(), x = Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)), n = segs.length;
    const [v0, v1] = segs[Math.min(n - 1, Math.floor(x * n))], end = (nr.peaks?.length ?? 0) / 100 || v1, span = v1 - v0;
    let s = v0, len = span;
    if (e.ctrlKey || e.metaKey) { const t = T(x); len = Math.max(0.2, Math.min(600, span * (e.deltaY > 0 ? 1.25 : 0.8))); s = t - x * len; }
    else s += ((e.deltaX || e.deltaY) / box.width) * span;
    s = Math.max(Math.min(0, end - len), Math.min(end - len, s));
    win = [s, s + len];
  }
  let live = $state(null); // a cut while one of its edges is dragged: {i, a, b}
  const edges = j => (live?.i === j.i ? [live.a, live.b] : [j.a, j.b]);
  let la = $derived(live?.i === hand ? live.a : a), lb = $derived(live?.i === hand ? live.b : b);
  const X = t => { // a time as a share of the width, or -1 where it is not shown
    const n = segs.length, i = segs.findIndex(s => t >= s[0] && t <= s[1]);
    return i < 0 ? -1 : (i + (t - segs[i][0]) / (segs[i][1] - segs[i][0])) / n;
  };
  const T = x => { const n = segs.length, i = Math.min(n - 1, Math.max(0, Math.floor(x * n))), s = segs[i]; return s[0] + (x * n - i) * (s[1] - s[0]); };
  const fit = (j, which, t) => { const [x, y] = edges(j); return +(which ? Math.min(Math.max(t, x, segs[0][0]), j.hi) : Math.max(Math.min(t, y, segs[0][1]), j.lo)).toFixed(2); };
  // What is out of the video at a moment: this cut as its edges stand, and every other cut in view.
  // `kept` is the stretches as they play, `said` the stretches as they are set, which the words go by.
  const within = (t, list) => list.some(k => t >= k[0] && t < k[1]);
  const gone = (t, list) => { // a cut being dragged counts as its edges stand
    const was = live && joins.find(j => j.i === live.i);
    return was ? (t >= live.a && t < live.b) || (!(t >= was.a && t < was.b) && !within(t, list)) : !within(t, list);
  };
  let cv = $state(), wide = $state(900);
  let fits = $derived.by(() => { // the words there is room for: zoomed out, not every one
    let free = -1; const out = [];
    for (const w of words) {
      const x = X((w[1] + w[2]) / 2), half = (w[0].length * 3.6 + 5) / wide; // ponytail: a guess at the width of 12 px text, measure it if words collide
      if (x >= 0 && x - half >= free) { out.push([w, x]); free = x + half; }
    }
    return out;
  });
  $effect(() => { // the sound, what is cut out in red, and the playhead
    const peaks = nr.peaks; if (!cv || !peaks) return;
    const d = devicePixelRatio || 1, w = Math.round(cv.clientWidth * d), h = Math.round(cv.clientHeight * d);
    if (!w || !h) return;
    if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
    const g = cv.getContext("2d"), css = getComputedStyle(cv), dim = css.getPropertyValue("--dim"), red = css.getPropertyValue("--marigold");
    g.clearRect(0, 0, w, h);
    for (let x = 0; x < w; x++) {
      const t0 = T(x / w), t1 = T((x + 1) / w); let m = 0;
      for (let i = Math.floor(t0 * 100); i <= Math.floor(t1 * 100) && i < peaks.length; i++) if (i >= 0 && peaks[i] > m) m = peaks[i];
      const bar = Math.max(1, (m / 255) * (h - 4)), out = gone(t0, kept);
      if (out && !(t0 >= la && t0 < lb)) { g.globalAlpha = 0.12; g.fillStyle = red; g.fillRect(x, 0, 1, h); } // another cut: tinted as the one in hand is
      g.globalAlpha = out ? 0.45 : 1; g.fillStyle = out ? red : dim; g.fillRect(x, (h - bar) / 2, 1, bar);
    }
    g.globalAlpha = 1;
    const p = X(source); if (p >= 0) { g.fillStyle = css.getPropertyValue("--text"); g.fillRect(Math.round(p * w) - d / 2, 0, d, h); }
  });
  function drag(e, j, which) {
    const box = cv.getBoundingClientRect(); e.currentTarget.setPointerCapture(e.pointerId); e.preventDefault();
    const move = ev => { const t = fit(j, which, T(Math.max(0, Math.min(1, (ev.clientX - box.left) / box.width)))), [x, y] = edges(j); live = which ? { i: j.i, a: x, b: t } : { i: j.i, a: t, b: y }; };
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); const [x, y] = edges(j); live = null; onchange(x, y, j.i); }; // unmoved too: a press takes the cut in hand
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  }
  function mark(e) { // on the sound itself: a click plays from there, a drag marks a part
    const box = cv.getBoundingClientRect(), n = segs.length, at = ev => Math.max(0, Math.min(1, (ev.clientX - box.left) / box.width));
    const x0 = at(e), seg = Math.min(n - 1, Math.floor(x0 * n)), within = x => Math.max(seg / n, Math.min((seg + 1) / n - 1e-6, x)); // a part stays on its side of a wide cut
    let moved = false;
    const move = ev => { if (Math.abs(ev.clientX - e.clientX) > 4) moved = true; if (moved) { const x = within(at(ev)); part = [+T(Math.min(x0, x)).toFixed(2), +T(Math.max(x0, x)).toFixed(2)]; } };
    const up = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", up);
      if (moved && part[1] - part[0] >= 0.03) onloop(part, true); else { part = null; onloop(null); onseek(+T(x0).toFixed(2)); }
    };
    addEventListener("pointermove", move); addEventListener("pointerup", up);
  }
  const cutPart = () => { const [x, y] = [Math.max(part[0], lo), Math.min(part[1], hi)]; part = null; onloop(null); if (y > x) onchange(+x.toFixed(2), +y.toFixed(2), hand); };
  $effect(() => { a; b; part = null; }); // another cut: what was marked is gone
  function nudge(e, j, which) {
    const way = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (!way) return;
    e.preventDefault(); e.stopPropagation();
    const t = fit(j, which, (which ? j.b : j.a) + way * STEP * (e.shiftKey ? 5 : 1));
    if (t !== (which ? j.b : j.a)) onchange(which ? j.a : t, which ? t : j.b, j.i);
  }
</script>

<svelte:document onpointerdown={e => { if (part && !e.target.closest(".join")) { part = null; onloop(null); } }} />

<div class="join">
  <div class="jhead"><b>{label}</b><small>{(lb - la).toFixed(2)} s goes out</small><span class="grow"></span>
    {#if part}
      <small>{(part[1] - part[0]).toFixed(2)} s marked</small>
      <button class="tx strong" title="The cut becomes the marked part" onclick={cutPart}>Cut this</button>
    {/if}
    {#if win}<button class="tx" title="The view as it was: close on the cut" onclick={() => (win = null)}>Fit</button>{/if}
    <button class="tx" title="Hear the join: a second before the cut, and a second after" onclick={() => { part = null; onloop(null); onplay(); }}>Hear it</button>
    <button class="tx" aria-label="Close" title="Close" onclick={onclose}>Done</button></div>
  <div class="jwave" bind:clientWidth={wide}>
    <canvas bind:this={cv} title="Click to play from there. Drag to mark a part. The wheel moves along, Ctrl and the wheel zoom." onpointerdown={mark} onwheel={wheel}></canvas>
    {#if part && X(part[0]) >= 0 && X(part[1]) >= 0}<i class="jsel" style:left="{X(part[0]) * 100}%" style:width="{(X(part[1]) - X(part[0])) * 100}%"></i>{/if}
    {#if X(la) >= 0 && X(lb) >= 0}<i class="jout" style:left="{X(la) * 100}%" style:width="{(X(lb) - X(la)) * 100}%"></i>{/if}
    {#each joins as j (j.i)}{@const [x, y] = edges(j)}
      {#if X(x) >= 0}<button class="jedge" class:hand={j.i === hand} style:left="{X(x) * 100}%" aria-label="Where stretch {j.i + 1} ends" title="Drag, or the arrow keys: where stretch {j.i + 1} ends. {clock(x, 2)}" onpointerdown={e => drag(e, j, 0)} onkeydown={e => nudge(e, j, 0)}></button>{/if}
      {#if X(y) >= 0}<button class="jedge" class:hand={j.i === hand} style:left="{X(y) * 100}%" aria-label="Where stretch {j.i + 2} starts" title="Drag, or the arrow keys: where stretch {j.i + 2} starts. {clock(y, 2)}" onpointerdown={e => drag(e, j, 1)} onkeydown={e => nudge(e, j, 1)}></button>{/if}
    {/each}
  </div>
  <div class="jwords">{#each fits as [w, x]}<span class:out={gone((w[1] + w[2]) / 2, said)} style:left="{x * 100}%">{w[0]}</span>{/each}</div>
</div>

<style>
  .join { border-radius: 16px; background: var(--raised); margin-bottom: 10px; overflow: hidden; padding: 4px 6px; }
  .jhead { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 4px 0 10px; } .jhead b { font-weight: 600; } small { color: var(--dim); } .tx { height: 30px; padding: 0 10px; font-weight: 600; border-radius: 9px; } .tx:hover { background: var(--hover); } .strong { color: var(--marigold-text); }
  .jwave { position: relative; height: 64px; border-radius: 11px; background: var(--page); overflow: hidden; } canvas { width: 100%; height: 100%; display: block; cursor: text; }
  .jout { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--marigold) 14%, transparent); pointer-events: none; } .jsel { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--text) 18%, transparent); pointer-events: none; }
  .jedge { position: absolute; top: 0; bottom: 0; width: 13px; margin-left: -6px; padding: 0; cursor: ew-resize; touch-action: none; } .jedge::before { content: ""; position: absolute; left: 5px; top: 0; bottom: 0; width: 3px; background: var(--marigold); } .jedge:not(.hand)::before { opacity: .5; }
  .jwords { position: relative; height: 24px; font-size: 13.5px; overflow: hidden; } .jwords span { position: absolute; top: 3px; translate: -50% 0; white-space: nowrap; color: var(--dim); } .jwords .out { color: var(--faint); text-decoration: line-through; }
</style>
