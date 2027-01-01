<script>
  // What is drawn on a clip of the timeline: where its sound goes on alone, how far it is out of
  // step, its movement points, its markers, and a sound's level, which is dragged.
  import { app, ax, toEdit, saveSeq } from "../core.svelte.js";
  import { adrift, choose, copy, dB, gainOf, halves, markerAt, markers, PAINT, picked, rate, trackOf, trySeq } from "../seq.svelte.js";
  // `X`: a second of the recording in pixels from the left, `per`: seconds a pixel, `x` and `w`: the clip's place.
  let { clip: c, X, W, per, x, w, goes } = $props(); // `goes`: one file goes on through the cut before it
  let t = $derived(trackOf(c));
  // The markers on a clip, where they stand on it.
  const on = c => { x; w; return markers().filter(m => m.clip === c.id && markerAt(m) != null).map(m => ({ m, x: X(c.start) + (markerAt(m) - ax(c.start)) / per })); };
  // Where a sound goes on over what is not its picture, in pixels from its start: [left, width].
  const overhang = c => { x; w; const v = halves(c).find(o => trackOf(o)?.kind === "video"); if (!v) return []; const a = X(c.start), b = X(c.end), from = X(v.start), to = X(v.end); return [[0, from - a], [to - a, b - to]].filter(([, wide]) => wide > 2); };
  const frames = c => { x; w; const n = Math.round(adrift(c) * (app.Q.seq.fps || 30)); return n && `${n > 0 ? "+" : ""}${n} ${Math.abs(n) === 1 ? "frame" : "frames"}`; };
  /* ---- a sound's level, dragged on the clip: top +12 dB, bottom -40 dB ---- */
  const TOP = 12, LOW = -40, lvl = c => Math.max(0, Math.min(100, ((Math.max(LOW, dB(c.gain ?? 1)) - LOW) / (TOP - LOW)) * 100));
  let showDb = $state(null); // { id, d } while dragged
  function level(e, c) {
    if (e.button) return; e.stopPropagation(); e.preventDefault(); choose(c.id);
    const r = e.currentTarget.parentElement.getBoundingClientRect();
    const move = ev => {
      const f = 1 - Math.max(0, Math.min(1, (ev.clientY - r.top - 3) / (r.height - 6))), d = Math.round((LOW + f * (TOP - LOW)) * 2) / 2;
      const s = copy(), x = s.clips.find(y => y.id === c.id); x.gain = gainOf(d); if (x.gain === 1) delete x.gain;
      trySeq(s); showDb = { id: c.id, d };
    };
    const up = () => { removeEventListener("pointermove", move); if (showDb) saveSeq(JSON.parse(JSON.stringify(app.Q.seq))); showDb = null; };
    addEventListener("pointermove", move); addEventListener("pointerup", up, { once: true });
  }
</script>

{#if t?.kind === "audio"}{#each overhang(c) as [l, wide]}<i class="hang" style:left="{l}px" style:width="{wide}px"></i>{/each}{/if}
{#if frames(c)}<b class="drift" title="Its sound and its picture are not in step. Right click to bring them together">{frames(c)}</b>{/if}
{#if rate(c) !== 1 && w > 52}<b class="pace" class:low={t?.kind === "audio"} title="It plays at {Math.round(rate(c) * 100)}% of its speed">{Math.round(rate(c) * 100)}%</b>{/if}
{#if goes}<i class="same" title="The same file goes on here. Right click to join it again"></i>{/if}
{#each (c.keys ?? []).filter(k => k.at >= 0 && k.at / per <= w) as k}<i class="kf" style:left="{k.at / per}px" title="A movement point"></i>{/each}
{#each on(c) as n (n.m.id)}<i class="note" style:left="{n.x - x - 5}px" style:background={PAINT[n.m.colour || "yellow"]} title={n.m.words || "A marker"}></i>{/each}
{#if t?.kind === "audio" && w > 20 && picked().includes(c.id)}<i class="gain" style:bottom="{lvl(c)}%" title="{dB(c.gain ?? 1)} dB: drag up or down" onpointerdown={e => level(e, c)}></i>{#if showDb?.id === c.id}<b class="db">{showDb.d > 0 ? "+" : ""}{showDb.d} dB</b>{/if}{/if}

<style>
  .pace { position: absolute; left: 5px; bottom: 3px; padding: 0 6px; border-radius: 6px; font-size: 12px; line-height: 17px; background: var(--ink); color: var(--text); pointer-events: none; z-index: 2; }
  .pace.low { left: auto; right: 6px; bottom: auto; top: 50%; translate: 0 -50%; }
  .same { position: absolute; left: -1px; top: 50%; width: 7px; height: 14px; margin-top: -7px; border: 2px solid var(--marigold); border-left: 0; border-radius: 0 7px 7px 0; z-index: 2; }
  .kf { position: absolute; bottom: 4px; width: 8px; height: 8px; margin-left: -4px; rotate: 45deg; background: var(--marigold); border-radius: 1px; }
  .gain { position: absolute; left: 0; right: 0; height: 7px; margin-bottom: -3px; cursor: ns-resize; background: linear-gradient(var(--marigold), var(--marigold)) center / 100% 2px no-repeat; }
  .db { position: absolute; right: 8px; top: 50%; translate: 0 -50%; font-size: 13px; background: var(--ink); padding: 1px 7px; border-radius: 7px; }
  .hang { position: absolute; top: 0; bottom: 0; background: color-mix(in srgb, var(--ink) 45%, transparent); pointer-events: none; }
  .drift { position: absolute; right: 5px; top: 3px; padding: 0 6px; border-radius: 6px; font-size: 12px; line-height: 17px; background: var(--red); color: var(--on-red); z-index: 2; }
  .note { position: absolute; top: 0; width: 10px; height: 9px; clip-path: polygon(0 0, 100% 0, 100% 50%, 50% 100%, 0 50%); z-index: 2; }
</style>
