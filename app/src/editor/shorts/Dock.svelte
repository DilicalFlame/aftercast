<script>
  // What is under the player: the short as a timeline, and the panel that is chosen there.
  import { hint } from "../../ui/actions.svelte.js";
  import { app, ui, nr, C, clock } from "../core.svelte.js";
  import { fit, loudest } from "../wave.js";
  import { lim } from "../layers.js";
  import Icon from "../../ui/Icon.svelte";
  import Animator from "../Animator.svelte";
  import Stretches from "./Stretches.svelte";
  import Words from "./Words.svelte";
  import { MIN, span } from "./short.svelte.js";
  // bottom: the panel that shows, and ondock chooses another.
  let { short, play, frame, bottom, ondock } = $props();
  const DOCK = [["timeline", "Timeline"], ["stretches", "Stretches"], ["animate", "Movement"], ["transcript", "Words"]];
  let V = $derived(app.V), P = $derived(app.P), sel = $derived(short.sel), layers = $derived(frame.layers), shot = $derived(frame.shot);
  // An edge of a stretch dragged on the timeline: the picture shows where it is, and it is kept when let go.
  let trimmed = $state(null);
  let track = $state(), head = $state(0), scrubbing = false;
  $effect(() => {
    const b = track?.children[play.cur], c = play.stretch; if (!b || !c) return;
    head = b.offsetLeft + lim((play.pos - short.before(play.cur)) / span(c), 0, 1) * b.offsetWidth;
    const box = track.parentElement;
    if (!scrubbing && (head < box.scrollLeft || head > box.scrollLeft + box.clientWidth - 20)) box.scrollLeft = head - box.clientWidth * 0.2;
  });
  function scrubTrack(e) { // the stretches as a seeker: a press goes there, a drag moves through the video
    if (e.button || trimmed) return;
    const row = e.currentTarget, was = play.hold();
    scrubbing = true;
    const to = ev => { // by the stretch under the pointer: a very short one is drawn wider than its time
      const kids = [...row.children].map(b => b.getBoundingClientRect());
      let i = kids.findIndex(r => ev.clientX < r.right); if (i < 0) i = kids.length - 1;
      play.seekItem(short.before(i) + lim((ev.clientX - kids[i].left) / kids[i].width, 0, 0.999) * span(sel.cuts[i]));
    };
    const done = () => { removeEventListener("pointermove", to); removeEventListener("pointerup", done); scrubbing = false; if (was) play.play(); };
    to(e); addEventListener("pointermove", to); addEventListener("pointerup", done);
  }
  function trim(e, i, which) {
    e.stopPropagation(); e.preventDefault(); if (e.button) return;
    const r = sel.item.ranges[i], x0 = e.clientX, per = (sel.length / e.currentTarget.closest(".track").scrollWidth) * r.speed;
    const move = ev => {
      const t = r[which] + (ev.clientX - x0) * per;
      trimmed = { i, which, t: +(which === "start" ? lim(t, 0, r.end - MIN) : lim(t, r.start + MIN, V.duration)).toFixed(2) }; play.seekSource(trimmed.t);
    };
    const done = () => {
      removeEventListener("pointermove", move); removeEventListener("pointerup", done);
      const h = trimmed; trimmed = null;
      if (h) short.setRange(i, { [which]: h.t }).then(() => play.seekItem(short.before(i) + (which === "end" ? Math.max(0, span(short.cuts[i]) - 0.05) : 0)));
    };
    addEventListener("pointermove", move); addEventListener("pointerup", done);
  }
  const wave = (cv, get) => { $effect(() => { // a stretch's sound
    ui.rev; bottom; const c = get(); if (!nr.peaks || !cv.clientWidth) return;
    const g = fit(cv), d = devicePixelRatio || 1, n = Math.floor(cv.width / (5 * d)), len = c.end - c.start; g.fillStyle = C.dim;
    for (let i = 0; i < n; i++) { const h = Math.max(3 * d, loudest(nr.peaks, c.start + (i / n) * len, c.start + ((i + 1) / n) * len) * cv.height); g.beginPath(); g.roundRect(i * 5 * d, (cv.height - h) / 2, 2.5 * d, h, 1.2 * d); g.fill(); }
  }); };
</script>

<div class="dock">
  <div class="chips">{#each DOCK as [k, name]}<button aria-pressed={bottom === k} disabled={k === "animate" && !frame.moves} title={k === "animate" && !frame.moves ? "Only a part of the picture, or layers, can move" : null} onclick={() => ondock(k)}>{name}</button>{/each}</div>
  {#if bottom === "timeline"}<div class="acts"><button class="tx" disabled={play.free} title="The stretch here becomes two{hint("stretch-split")}" onclick={() => short.split(play.at, play.source)}><Icon name="split" size={16} />Split</button><button class="btn small raised" title="A stretch from where you are" onclick={() => short.addRange(play.source)}><Icon name="plus" size={16} />Add a stretch</button></div>{/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroll" class:tall={bottom === "timeline"}><div class="track" bind:this={track} onpointerdown={scrubTrack}>{#each sel.cuts as c, i}<button class:on={i === play.cur && !play.free} style:flex-grow={span(c)} aria-label="Stretch {i + 1}" onclick={e => { if (!e.detail && !trimmed) play.toStretch(i); }}><b>{i + 1}</b><small>{trimmed?.i === i ? clock(trimmed.t) : clock(span(c), 0) + (c.speed !== 1 ? ", " + c.speed + "x" : "")}</small>
    {#if bottom === "timeline"}<canvas use:wave={() => sel.cuts[i] ?? c}></canvas><em class="say">{P.chunks.filter(l => !l.noise && l.e > c.start && l.s < c.end).map(l => l.t).join(" ")}</em>{/if}
    <!-- svelte-ignore a11y_no_static_element_interactions --><i class="edge l" title="Drag to move where it starts" onpointerdown={e => trim(e, i, "start")}></i><!-- svelte-ignore a11y_no_static_element_interactions --><i class="edge r" title="Drag to move where it ends" onpointerdown={e => trim(e, i, "end")}></i></button>{/each}</div>
    {#if !play.free && sel.length}<b class="head" style:left="{head}px"></b>{/if}</div>
  {#each sel.errors as e}<p class="red">{e}</p>{/each}
  {#if bottom === "timeline"}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="all" title="The whole recording: click to look anywhere in it" onclick={e => { const r = e.currentTarget.getBoundingClientRect(); play.seekSource(((e.clientX - r.left) / r.width) * V.duration); }}>
      <canvas use:wave={() => ({ start: 0, end: V.duration })}></canvas>
      {#each short.items as x}{#each x.cuts as c}<i class:on={x === sel} style:left="{(c.start / V.duration) * 100}%" style:width="{((c.end - c.start) / V.duration) * 100}%"></i>{/each}{/each}<b style:left="{(play.source / V.duration) * 100}%"></b></div>
    {#each sel.warnings as w}<p class="tip">{w}</p>{/each}
  {:else if bottom === "animate"}
    <div class="work">{#if play.free}<p class="tip">Go back into the short to move the picture.</p>{:else if shot.length}
      <Animator layers={shot} bind:ly={() => Math.max(0, shot.indexOf(layers?.[frame.ly])), v => (frame.ly = Math.max(0, (layers ?? shot).indexOf(shot[v])))} bind:kp={frame.kp} prog={play.prog} length={play.len} onseek={f => play.seekItem(short.before(play.cur) + lim(f, 0, 0.995) * play.len)} onkeep={list => frame.keepShot(list).then(() => (frame.work = null))} ontry={list => (frame.work = frame.merged(list))} />{/if}</div>
  {:else if bottom === "stretches"}
    <div class="work"><Stretches {short} {play} /></div>
  {:else}
    <div class="work words"><Words {short} {play} /></div>
  {/if}
</div>

<style>
  small { color: var(--dim); font-size: 14.5px; } em { font-style: normal; }
  .tip { color: var(--dim); font-size: 14.5px; margin: 8px 2px; }
  @container (max-width: 510px) { .dock .acts .tx { display: none; } } .dock { container-type: inline-size; position: relative; border-radius: 24px; background: var(--panel); padding: 12px; display: flex; flex-direction: column; min-height: 0; }
  .acts { position: absolute; right: 12px; top: 13px; display: flex; gap: 6px; align-items: center; } .acts .tx { display: flex; align-items: center; gap: 6px; padding: 0 10px; height: 34px; color: var(--dim); font-weight: 500; }
  .scroll { position: relative; overflow-x: auto; overflow-y: hidden; margin-top: 12px; flex: none; scrollbar-width: none; } .track { display: flex; gap: 4px; }
  .track button { position: relative; overflow: hidden; flex-basis: 0; min-width: 58px; height: 34px; border-radius: 9px; background: var(--raised); text-align: left; padding: 0 10px; white-space: nowrap; color: var(--dim); display: flex; align-items: center; gap: 8px; touch-action: none; }
  .track b { font-weight: 600; } .track small { font-size: 13px; } .track .on { background: var(--text); color: var(--page); } .track .on small { color: inherit; opacity: .7; }
  .tall .track button { height: 122px; border-radius: 14px; background: var(--raised); color: var(--text); flex-direction: row; flex-wrap: wrap; align-content: flex-start; padding: 8px 12px; } .tall .track .on { box-shadow: inset 0 0 0 3px var(--text); }
  .tall canvas { width: 100%; height: 50px; flex: none; } .tall em { width: 100%; overflow: hidden; text-overflow: ellipsis; color: var(--dim); font-size: 14.5px; } .tall .track .on small { color: var(--dim); opacity: 1; }
  .edge { position: absolute; top: 0; bottom: 0; width: 9px; cursor: ew-resize; touch-action: none; } .edge.l { left: 0; } .edge.r { right: 0; } .edge:hover { background: var(--marigold); }
  .head { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: var(--marigold); pointer-events: none; }
  .all { position: relative; height: 44px; margin-top: 12px; border-radius: 12px; background: var(--page); cursor: pointer; overflow: hidden; } .all canvas { position: absolute; inset: 8px 0; width: 100%; height: 28px; opacity: .5; }
  .all i { position: absolute; top: 0; bottom: 0; min-width: 3px; border-radius: 5px; background: color-mix(in srgb, var(--dim) 30%, transparent); } .all .on { background: color-mix(in srgb, var(--marigold) 42%, transparent); }
  .all b { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--marigold); } .work { flex: 1; min-height: 0; overflow: hidden auto; margin-top: 10px; }
</style>
