<script>
  // How a picture comes in after the one before it.
  import { app, ui, toEdit, audio, seekTo, play, un, ax } from "./core.svelte.js";
  import { change, copy, trans, WAYS, wayOf, nameOf, clipUrl, media, scenesTrack, live } from "./seq.svelte.js";
  import { saveSeq } from "./core.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  let { c } = $props();

  let kinds = $derived([...new Set(app.Q.transitions.map(n => n.split("-")[0]))].filter(k => WAYS[k]));
  let row = $derived(app.Q.seq.clips.filter(x => x.track === scenesTrack() && !x.style && !x.text).sort((a, b) => a.start - b.start));
  let before = $derived(row[row.findIndex(x => x.id === c.id) - 1]);
  let now = $derived(trans(c.into)), kind = $derived((c.into || "cut").split(/[- ]/)[0]);
  let ways = $derived(app.Q.transitions.filter(n => n.split("-")[0] === kind && n.includes("-"))); // the sides it can come from
  let byHand = $derived(row.slice(1).filter(x => x.into).length);
  const face = x => { const m = x && media(x), u = !x ? "" : x.asset && m?.thumb ? `asset/thumb/${x.asset}` : m?.kind === "image" ? clipUrl(x) : ""; return u ? `url(${JSON.stringify(u)})` : null; };
  const use = name => change(c.id, x => { if (name === "cut") delete x.into; else x.into = name + (now && name.split("-")[0] === kind ? " " + now.d : ""); });
  const pickKind = k => use(app.Q.transitions.find(n => n === k) ?? app.Q.transitions.find(n => n.split("-")[0] === k));
  const FROM = { left: "To the left", right: "To the right", up: "Upwards", down: "Downwards" };
  function hear() { seekTo(un(Math.max(0, toEdit(c.start) - 1))); play(); const end = ax(c.start) + 1.2, id = setInterval(() => { if (audio.paused || ax(audio.currentTime) > end) { clearInterval(id); if (!audio.paused) audio.pause(); } }, 60); }
  function everywhere() { const s = copy(), ids = new Set(row.slice(1).map(x => x.id)); for (const x of s.clips) if (ids.has(x.id)) { if (c.into) x.into = c.into; else delete x.into; } saveSeq(s); }
</script>

<header>
  <span class="face"><Icon name="trans" size={20} /></span>
  <div class="grow"><b>{wayOf(c.into)}</b><small class="say">{before ? nameOf(before) + " into " : ""}{nameOf(c)}</small></div>
  <button class="tool" title="Back to the picture" aria-label="Back to the picture" onclick={() => (ui.join = "")}><Icon name="close" size={18} /></button>
</header>
<div class="box">
  <div class="tiles">
    {#each kinds as k}
      <button class="tx-{k}" aria-pressed={k === kind} onclick={() => pickKind(k)}><i><u style:background-image={face(before)}></u><u style:background-image={face(c)}></u></i>{WAYS[k]}</button>
    {/each}
  </div>
  {#if ways.length > 1}<div class="chips">{#each ways as w}<button aria-pressed={(c.into || "").split(" ")[0] === w} onclick={() => use(w)}>{FROM[w.split("-")[1]] ?? w.split("-")[1]}</button>{/each}</div>{/if}
  {#if now}<Slide label="Lasts" value={now.d} min={0.1} max={2} step={0.05} say={v => v.toFixed(2).replace(/0$/, "") + " s"} {...live((v, how) => change(c.id, x => { x.into = now.name + " " + v; }, how))} />{/if}
  <div class="row"><button class="btn small raised" onclick={hear}><Icon name="play" size={18} />Play it</button><button class="quiet" onclick={everywhere}>Use it for every join</button></div>
</div>
<p>{byHand} of {Math.max(0, row.length - 1)} joins are set by hand</p>

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 14px 14px 8px; background: none; height: auto; }
  .face { width: 56px; height: 40px; border-radius: 10px; background: var(--raised); display: grid; place-items: center; } b { font: 600 17px var(--head); display: block; } small { color: var(--dim); font-size: 14px; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .box { flex: 1; overflow-y: auto; padding: 8px 14px; display: grid; align-content: start; gap: 12px; scrollbar-width: thin; }
  .tiles { display: grid; grid-template-columns: repeat(3, 1fr); gap: 7px; } .tiles button { border-radius: 12px; background: var(--raised); overflow: hidden; font-size: 14px; font-weight: 500; color: var(--dim); height: 65px; display: grid; grid-template-rows: 1fr 24px; }
  .tiles button:hover, .tiles [aria-pressed="true"] { color: var(--text); } .tiles [aria-pressed="true"] { box-shadow: 0 0 0 2.5px var(--marigold); font-weight: 600; }
  i { position: relative; overflow: hidden; background: #000; } u { position: absolute; inset: 0; background: #55555c center / cover; } u + u { left: 50%; background-color: #a9a8a4; }
  .tiles button:hover u + u { left: 0; animation: in .9s ease-in-out infinite; } .tiles .tx-cut:hover u + u, .tiles .tx-match:hover u + u { animation: none; }
  .tiles :is(.tx-dissolve, .tx-dip, .tx-flash, .tx-blur, .tx-match):hover u + u { animation-name: fade; } .tiles .tx-zoom:hover u + u { animation-name: zoom; } .tiles .tx-iris:hover u + u { animation-name: iris; } .tiles .tx-wipe:hover u + u { animation-name: wipe; }
  .tx-flash i { background: #fff; }
  @keyframes in { from { transform: translateX(100%); } 60%, to { transform: none; } } @keyframes fade { from { opacity: 0; } 60%, to { opacity: 1; } } @keyframes zoom { from { transform: scale(.2); opacity: 0; } 60%, to { transform: none; opacity: 1; } }
  @keyframes iris { from { clip-path: circle(0); } 60%, to { clip-path: circle(75%); } } @keyframes wipe { from { clip-path: inset(0 100% 0 0); } 60%, to { clip-path: inset(0); } }
  .chips { flex-wrap: wrap; } .row { display: flex; align-items: center; gap: 4px; } p { color: var(--dim); font-size: 14px; margin: 0; padding: 10px 16px 18px; }
</style>
