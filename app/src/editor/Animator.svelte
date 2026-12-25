<script>
  // Movement: how each layer's view moves while a stretch plays. A row for each layer, a
  // point where its view is set; between points it glides. The point in hand is the box on the
  // picture, and the numbers here.
  import { clock } from "./core.svelte.js";
  import Num from "./Num.svelte";
  import { lim, r3, round, pts, withPts, view, moving, differ, sized, EASES } from "./layers.js";

  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  let { layers, ly = $bindable(), kp = $bindable(), prog, length, onseek, onkeep, ontry } = $props();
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

<div class="bar">
  {#each [["in", "Zoom in"], ["out", "Zoom out"], ["hold", "Hold"]] as [how, name]}<button class="tx" title={how === "hold" ? "It stays as it is until the next point" : "From this point on"} onclick={() => glide(how)}>{name}</button>{/each}
  <button class="btn small raised" title="It is set as it is here" onclick={() => addKey()}><Icon name="plus" size={16} />Add a point</button>
</div>
<div class="rows">
  {#each layers.map((x, k) => [x, k]).reverse() as [x, k] (k)}
    <button class="name" class:on={k === ly} onclick={() => { ly = k; kp = 0; }}>{layers.length > 1 ? x.name || "part" : "Picture"}</button>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="lane" class:on={k === ly} title="Double click for a point here" onpointerdown={e => scrub(e, k)} ondblclick={e => addKey(k, frac(e))}>
      {#each spans(x) as [a, b]}<i style:left="{a.at * 100}%" style:width="{(b.at - a.at) * 100}%"></i>{/each}
      {#each pts(x) as p, i}<button class:on={k === ly && i === ki} style:left="{at(k, i, p) * 100}%" aria-label="Point at {clock(p.at * length, 1)}" title={i ? "Drag to move it in time" : "Where it begins"} onpointerdown={e => hold(e, k, i)} ondblclick={e => e.stopPropagation()}></button>{/each}
      <b style:left="{prog * 100}%"></b></div>
  {/each}
</div>
<div class="nums">
  <span><button class="tool" aria-label="The point before" title="The point before" disabled={!ki} onclick={() => go(ki - 1)}><Icon name="left" size={16} /></button>Point {ki + 1} of {P.length}<button class="tool" aria-label="The next point" title="The next point" disabled={ki >= P.length - 1} onclick={() => go(ki + 1)}><Icon name="right" size={16} /></button></span>
  <Num label="At" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} disabled={!ki} value={+(key.at * length).toFixed(2)} {...live(setTime)} />
  <Num label="Zoom" unit="%" min={50} max={400} base={100} disabled={!ki} value={zoom} title="How close, against where it begins" {...live(z => setRect(sized(key.r, P[0].r.w / (z / 100))))} />
  <Num label="X" unit="%" min={0} max={100} base={50} value={centre("x", "w")} title="Across the picture" {...live(v => setCentre("x", "w", v))} />
  <Num label="Y" unit="%" min={0} max={100} base={50} value={centre("y", "h")} title="Down the picture" {...live(v => setCentre("y", "h", v))} />
  <Num label="Turn" unit="&deg;" min={-180} max={180} base={0} value={key.rotate} title="Turned, in degrees" {...live(v => setProp("rotate", v))} />
  {#if ki}<label>Arrives <Choose label="Arrives" value={key.ease ?? "smooth"} options={Object.keys(EASES).map(e => [e, NAMES[e]])} pick={v => setProp("ease", v)} /></label>
    <button class="tool" aria-label="Take this point away" title="Take this point away" onclick={removeKey}><Icon name="trash" size={16} /></button>{/if}
</div>
<div class="nums">
  <Num label="Light" min={-100} max={100} base={0} value={Math.round(key.bright * 100)} title="Darker or lighter" {...live(v => setProp("bright", v / 100))} />
  <Num label="Colour" unit="%" min={0} max={200} base={100} value={Math.round(key.sat * 100)} title="None is grey" {...live(v => setProp("sat", v / 100))} />
  <Num label="Fades in" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} base={0} value={l.fade_in ?? 0} {...live(v => setOfLayer("fade_in", v))} />
  <Num label="Fades out" unit=" s" step={0.1} min={0} max={+length.toFixed(1)} base={0} value={l.fade_out ?? 0} {...live(v => setOfLayer("fade_out", v))} />
  <Num label="Blur" min={0} max={80} base={0} value={l.blur ?? 0} title="For a layer behind the others" {...live(v => setOfLayer("blur", v))} />
  <button class="tx" title="From this point on" onclick={() => glide("left")}>Pan left</button><button class="tx" title="From this point on" onclick={() => glide("right")}>Pan right</button>
  {#if P.length > 1}<button class="tx" onclick={still}>Keep it still</button>{/if}
</div>

<style>
  .bar { position: absolute; right: 12px; top: 13px; display: flex; align-items: center; gap: 2px; } .tx { height: 34px; padding: 0 10px; color: var(--dim); font-weight: 500; border-radius: 10px; } .tx:hover { background: var(--raised); color: var(--text); } .bar .btn { margin-left: 6px; }
  .rows { display: grid; grid-template-columns: 90px minmax(0, 1fr); gap: 6px 12px; user-select: none; } .name { text-align: left; padding: 0 4px; color: var(--dim); font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .name.on { color: var(--text); }
  .lane { position: relative; height: 34px; margin-right: 8px; border-radius: 10px; background: var(--page); cursor: pointer; touch-action: none; } .lane.on { background: var(--raised); } .lane i { position: absolute; top: 50%; height: 4px; margin-top: -2px; background: var(--faint); pointer-events: none; } .lane b { position: absolute; top: -3px; bottom: -3px; width: 2px; margin-left: -1px; background: var(--marigold); pointer-events: none; }
  .lane button { position: absolute; top: 50%; width: 15px; height: 15px; min-height: 0; margin: -7.5px 0 0 -7.5px; border-radius: 3px; rotate: 45deg; background: var(--dim); cursor: grab; } .lane button:hover { background: var(--text); } .lane button.on { background: var(--marigold); }
  .nums { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 8px; } .nums > span:first-child:not(:global(.num)) { display: flex; align-items: center; font-weight: 600; white-space: nowrap; } label { display: flex; align-items: center; color: var(--dim); }
</style>
