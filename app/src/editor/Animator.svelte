<script>
  // Animate: how each layer's view moves while a stretch plays. A row for each layer, a
  // key where its view is set; between keys it glides. The key in hand is the box on the
  // picture, and the numbers here.
  import { clock } from "./core.svelte.js";
  import Num from "./Num.svelte";
  import { lim, r3, round, pts, withPts, view, moving, differ, sized, EASES } from "./layers.js";

  let { layers, ly = $bindable(), kp = $bindable(), prog, length, stretch, own, canOwn, onown, onseek, onkeep, ontry } = $props();
  let l = $derived(layers[Math.min(ly, layers.length - 1)]), P = $derived(pts(l)), ki = $derived(Math.min(kp, P.length - 1)), key = $derived(P[ki]);
  let held = $state(null); // a key being slid in time: {k, i, at}
  // A number being slid is tried on the picture at every step, and kept when it is let go.
  let trying = false;
  const keep = list => (trying ? ontry : onkeep)(list);
  const live = fn => ({ ontry: v => { trying = true; try { fn(v); } finally { trying = false; } }, onchange: fn });
  const put = (k, list) => keep(layers.map((x, i) => (i === k ? withPts(x, list) : x)));
  const go = i => { kp = i; onseek(P[i].at); };
  const frac = (e, el = e.currentTarget) => { const b = el.getBoundingClientRect(); return lim((e.clientX - b.left) / b.width, 0, 1); };

  function addKey(k = ly, at = prog) {
    at = r3(lim(at, 0, 1)); const Q = pts(layers[k]), near = Q.findIndex(p => Math.abs(p.at - at) < 0.02);
    ly = k;
    if (near >= 0) { kp = near; return; }
    const v = view(layers[k], at), list = [...Q, { ...v, at, ease: "smooth", r: round(v.r), to: round(v.to), rotate: r3(v.rotate), bright: r3(v.bright), sat: r3(v.sat) }].sort((a, b) => a.at - b.at);
    kp = list.findIndex(p => p.at === at); put(k, list);
  }
  function removeKey() { // the first gone: the next is where it begins
    if (P.length < 2) return;
    const list = P.filter((_, i) => i !== ki); list[0] = { ...list[0], at: 0 };
    kp = Math.max(0, ki - 1); put(ly, list);
  }
  const still = () => { kp = 0; put(ly, [P[0]]); };
  const setProp = (name, v) => put(ly, P.map((p, i) => (i === ki ? { ...p, [name]: v } : p))); // of the key in hand
  const setOfLayer = (name, v) => keep(layers.map((x, i) => (i === ly ? { ...x, [name]: v || undefined } : x))); // of the layer, over the whole stretch
  const NAMES = { smooth: "Smoothly", linear: "At one speed", in: "Slow, then fast", out: "Fast, then slow", cut: "A jump" };
  const setRect = r => put(ly, P.map((p, i) => (i === ki ? { ...p, r } : p)));
  function setTime(s) { // seconds into the stretch
    const at = lim(s / length, (P[ki - 1]?.at ?? 0) + 0.01, P[ki + 1] ? P[ki + 1].at - 0.01 : 1);
    put(ly, P.map((p, i) => (i === ki ? { ...p, at } : p))); onseek(at);
  }
  function glide(how) { // from the key in hand to the next: one is made at the end if there is none
    let i = ki; if (!P[i + 1] && P[i].at >= 0.995 && i > 0) i--;
    const a = P[i].r, r = { in: sized(a, a.w * 0.7), out: sized(a, a.w / 0.7), left: { ...a, x: r3(lim(a.x - a.w * 0.35, 0, 1 - a.w)) }, right: { ...a, x: r3(lim(a.x + a.w * 0.35, 0, 1 - a.w)) }, hold: a }[how];
    const list = P[i + 1] ? P.map((p, n) => (n === i + 1 ? { ...p, r } : p)) : [...P, { ...P[i], at: 1, r, ease: "smooth" }];
    kp = i + 1; put(ly, list); onseek(list[i + 1].at);
  }
  // The playhead taken along a track.
  function scrub(e, k) {
    if (e.button) return;
    const el = e.currentTarget; if (k != null && k !== ly) { ly = k; kp = 0; }
    onseek(frac(e, el));
    const move = ev => onseek(frac(ev, el)), done = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", done); };
    addEventListener("pointermove", move); addEventListener("pointerup", done);
  }
  // A key taken: it is the one in hand, and slides in time between its neighbours.
  function hold(e, k, i) {
    e.stopPropagation(); if (e.button) return;
    const Q = pts(layers[k]), el = e.currentTarget.parentElement, x0 = e.clientX;
    ly = k; kp = i; onseek(Q[i].at);
    const move = ev => {
      if (!i || (!held && Math.abs(ev.clientX - x0) < 4)) return;
      held = { k, i, at: lim(frac(ev, el), Q[i - 1].at + 0.01, Q[i + 1] ? Q[i + 1].at - 0.01 : 1) };
    };
    const done = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", done);
      const h = held; held = null; if (!h) return;
      put(k, Q.map((p, n) => (n === i ? { ...p, at: h.at } : p))); onseek(h.at);
    };
    addEventListener("pointermove", move); addEventListener("pointerup", done);
  }
  const at = (k, i, p) => (held?.k === k && held.i === i ? held.at : p.at);
  const spans = x => { const Q = pts(x); return Q.slice(1).map((p, i) => [Q[i], p]).filter(([a, b]) => differ(a, b)); };
  let step = $derived(length <= 12 ? 1 : length <= 40 ? 5 : 10);
  let zoom = $derived(Math.round((P[0].r.w / key.r.w) * 100));
  const centre = (side, len) => Math.round((key.r[side] + key.r[len] / 2) * 100);
  const setCentre = (side, len, v) => setRect({ ...key.r, [side]: r3(lim(v / 100 - key.r[len] / 2, 0, 1 - key.r[len])) });
</script>

<div class="animator">
  <div class="abar">
    <button class="btn small" title="A key for {l.name || 'this layer'} at the playhead: its view is set there" onclick={() => addKey()}>Add a key</button>
    <span class="sep"></span>
    <small>From this key on</small>
    <button class="tx" onclick={() => glide("in")}>Zoom in</button><button class="tx" onclick={() => glide("out")}>Zoom out</button>
    <button class="tx" onclick={() => glide("left")}>Pan left</button><button class="tx" onclick={() => glide("right")}>Pan right</button>
    <button class="tx" title="The view stays as it is until the next key" onclick={() => glide("hold")}>Hold</button>
    <span class="grow"></span>
    {#if moving(l) || P.length > 1}<button class="tx" title="Take every key of this layer away: it stays still" onclick={still}>Keep it still</button>{/if}
    {#if canOwn}<button class="tx" aria-pressed={own} title="This stretch animated in its own way, the others as the video" onclick={onown}>Only stretch {stretch}</button>{/if}
  </div>

  <div class="atl">
    <div class="arow"><span class="aname"></span>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="atrack ruler" title="Drag to move through the stretch" onpointerdown={e => scrub(e)}>
        {#each { length: Math.floor(length / step) + 1 } as _, n}<i style:left="{((n * step) / length) * 100}%">{clock(n * step, 0)}</i>{/each}
        <b style:left="{prog * 100}%"></b>
      </div>
    </div>
    {#each layers.map((x, k) => [x, k]).reverse() as [x, k] (k)}
      <div class="arow" class:on={k === ly}>
        <button class="aname" onclick={() => { ly = k; kp = 0; }}>{k + 1} {x.name || "part"}</button>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="atrack" title="Double click for a key here" onpointerdown={e => scrub(e, k)} ondblclick={e => addKey(k, frac(e))}>
          {#each spans(x) as [a, b]}<i class="span" style:left="{a.at * 100}%" style:width="{(b.at - a.at) * 100}%"></i>{/each}
          {#each pts(x) as p, i}
            <button class="key" class:on={k === ly && i === ki} style:left="{at(k, i, p) * 100}%" aria-label="Key at {clock(p.at * length, 1)}" title="{i ? 'Drag to move it in time' : 'Where it begins'}" onpointerdown={e => hold(e, k, i)} ondblclick={e => e.stopPropagation()}></button>
          {/each}
          <b style:left="{prog * 100}%"></b>
        </div>
      </div>
    {/each}
  </div>

  <div class="akey">
    <b>{l.name || "part"}</b>
    <span class="keynav"><button class="tx" aria-label="The key before" title="The key before" disabled={!ki} onclick={() => go(ki - 1)}>&lsaquo;</button><small>key {ki + 1} of {P.length}</small><button class="tx" aria-label="The next key" title="The next key" disabled={ki >= P.length - 1} onclick={() => go(ki + 1)}>&rsaquo;</button></span>
    <Num label="At" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} disabled={!ki} value={+(key.at * length).toFixed(2)} title="When, in seconds into the stretch" {...live(setTime)} />
    <Num label="Zoom" unit="%" min={50} max={400} base={100} disabled={!ki} value={zoom} title="How close, against where the layer begins" {...live(z => setRect(sized(key.r, P[0].r.w / (z / 100))))} />
    <Num label="X" unit="%" min={0} max={100} base={50} value={centre("x", "w")} title="The middle of the view, across the picture" {...live(v => setCentre("x", "w", v))} />
    <Num label="Y" unit="%" min={0} max={100} base={50} value={centre("y", "h")} title="The middle of the view, down the picture" {...live(v => setCentre("y", "h", v))} />
    <label title="How it comes here from the key before">Arrives<select disabled={!ki} value={key.ease ?? "smooth"} onchange={e => setProp("ease", e.target.value)}>{#each Object.keys(EASES) as e}<option value={e}>{NAMES[e]}</option>{/each}</select></label>
    <span class="grow"></span>
    <button class="tx" disabled={P.length < 2} title="Remove this key" onclick={removeKey}>Remove</button>
  </div>
  <div class="akey">
    <small>At this key</small>
    <Num label="Turn" unit="&deg;" min={-180} max={180} base={0} value={key.rotate} title="Turned, in degrees" {...live(v => setProp("rotate", v))} />
    <Num label="Light" min={-100} max={100} base={0} value={Math.round(key.bright * 100)} title="Darker or lighter" {...live(v => setProp("bright", v / 100))} />
    <Num label="Colour" unit="%" min={0} max={200} base={100} value={Math.round(key.sat * 100)} title="How much colour: none is grey" {...live(v => setProp("sat", v / 100))} />
    <span class="sep"></span>
    <small>The layer</small>
    <Num label="Fade in" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} base={0} value={l.fade_in ?? 0} title="Seconds over which it appears as the stretch begins" {...live(v => setOfLayer("fade_in", v))} />
    <Num label="Fade out" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} base={0} value={l.fade_out ?? 0} title="Seconds over which it goes as the stretch ends" {...live(v => setOfLayer("fade_out", v))} />
    <Num label="Blur" min={0} max={80} base={0} value={l.blur ?? 0} title="Blurred: for a layer behind the others" {...live(v => setOfLayer("blur", v))} />
  </div>
</div>
