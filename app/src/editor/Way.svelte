<script>
  // How a picture comes in after the one before it, played by the two pictures at the top.
  import { onMount } from "svelte";
  import { app, ui, toEdit, audio, seekTo, play, un, ax, doSeq } from "./core.svelte.js";
  import { beside, change, clipUrl, drawn, FIELDS, laid, live, media, nameOf, pick, said, scenesTrack, sourceAt, trans, veil, WAYS, wayOf } from "./seq.svelte.js";
  import { everyFrame } from "./frames.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  let { c } = $props();

  let kinds = $derived([...new Set(app.Q.transitions.map(n => n.split("-")[0]))].filter(k => WAYS[k]));
  let row = $derived(laid(scenesTrack()).map(x => x.c)), before = $derived(beside(c, "start"));
  let now = $derived(trans(c.into)), kind = $derived((c.into || "cut").split(/[- ]/)[0]), has = $derived(FIELDS[kind] ?? []);
  let ways = $derived(app.Q.transitions.filter(n => n.split("-")[0] === kind && n.includes("-"))); // the sides it can come from
  let byHand = $derived(row.slice(1).filter(x => x.into).length);
  const write = (x, words) => { if (!words || words === "cut") delete x.into; else x.into = words; };
  const use = name => change(c.id, x => write(x, now && trans(name) ? said({ ...now, ...trans(name), d: name.split("-")[0] === kind ? now.d : trans(name).d, at: now.at, ease: now.ease, soft: now.soft, colour: now.colour, sound: now.sound }) : name));
  const pickKind = k => use(app.Q.transitions.find(n => n === k) ?? app.Q.transitions.find(n => n.split("-")[0] === k));
  const set = (k, v, how) => change(c.id, x => write(x, said({ ...now, [k]: v })), how);
  const FROM = { left: "To the left", right: "To the right", up: "Upwards", down: "Downwards" };
  const heard = a => set("sound", a && "a" + a.id);
  function hear() { seekTo(un(Math.max(0, toEdit(c.start) - 1))); play(); const end = ax(c.start) + 1.2, id = setInterval(() => { if (audio.paused || ax(audio.currentTime) > end) { clearInterval(id); if (!audio.paused) audio.pause(); } }, 60); }
  const everywhere = () => doSeq({ do: "ways", ids: row.filter(x => beside(x, "start")).map(x => x.id), into: [c.into || "cut"] });

  // The last picture before the cut and the first after it, as the export has them.
  const fps = app.Q.seq.fps || 30, still = (x, t) => `url(${JSON.stringify(media(x)?.kind === "image" ? clipUrl(x) : `media/frame?clip=${encodeURIComponent(x.id)}&at=${Math.max(0, t).toFixed(4)}&v=${encodeURIComponent(x.file ?? x.asset)}`)})`;
  let old = $derived(before && !before.text ? still(before, sourceAt(before, ax(before.end) - ax(before.start) - 1 / fps)) : null), young = $derived(c.text ? null : still(c, c.from || 0));
  let q = $state(0), t0 = performance.now();
  onMount(() => everyFrame(() => { const d = now?.d ?? 0.5, t = ((performance.now() - t0) / 1000) % (d + 1.2); q = now ? Math.max(0, Math.min(1, (t - 0.6) / d)) : +(t > 0.6); return true; }));
  let both = $derived(now?.kind === "reveal" ? [true, false] : [false, true]), over = $derived(now && veil(now, q));
  const look = (inn, q) => { if (!now) return inn ? `opacity:${q}` : ""; const l = drawn(now, q, inn); return `transform:${l.tx || "none"};opacity:${l.op};mask-image:${l.mask || "none"};filter:${l.blur ? `blur(${l.blur}px)` : "none"}`; };
</script>

<header>
  <button class="show" title="Play it in the video" aria-label="Play it in the video" onclick={hear}>{#each both as inn (inn)}<i style="{look(inn, q)};background-image:{inn ? young : old}"></i>{/each}{#if over}<i style:background={over.c} style:opacity={over.a}></i>{/if}</button>
  <div class="grow"><b>{wayOf(c.into)}</b><small class="say">{before ? nameOf(before) + " into " : ""}{nameOf(c)}</small></div>
  <button class="tool" title="Back to the picture" aria-label="Back to the picture" onclick={() => (ui.join = "")}><Icon name="close" size={18} /></button>
</header>
<div class="box">
  <div class="tiles">{#each kinds as k}<button aria-pressed={k === kind} onclick={() => pickKind(k)}>{WAYS[k]}</button>{/each}</div>
  {#if ways.length > 1}<div class="chips sides">{#each ways as w}<button aria-pressed={now?.name === w} title={FROM[w.split("-")[1]]} aria-label={FROM[w.split("-")[1]]} onclick={() => use(w)}><i class={w.split("-")[1]}><Icon name="left" size={18} /></i></button>{/each}</div>{/if}
  {#if now}
    <Slide label="Lasts" value={now.d} min={0.1} max={2} step={0.05} say={v => v.toFixed(2).replace(/0$/, "") + " s"} {...live((v, how) => set("d", v, how))} />
    <div class="set"><span>On the cut</span><Choose label="Where it sits on the cut" value={now.at} options={[["before", "Ends at it"], ["middle", "In the middle"], ["after", "Begins at it"]]} pick={v => set("at", v)} /></div>
    {#if has.includes("ease")}<div class="set"><span>Moves</span><Choose label="How it moves" value={now.ease ?? ""} options={[["", "Evenly"], ["in", "Slow, then fast"], ["out", "Fast, then slow"], ["both", "Softly at both ends"]]} pick={v => set("ease", v)} /></div>{/if}
    {#if has.includes("soft")}<Slide label="Soft edge" value={Math.round((now.soft ?? (kind === "iris" ? 1 : 0)) * 100)} min={0} max={100} step={5} say={v => v + "%"} {...live((v, how) => set("soft", v / 100, how))} />{/if}
    {#if has.includes("colour")}<div class="set"><span>Through</span><input type="color" aria-label="The colour it goes through" value={now.colour ?? (kind === "flash" ? "#ffffff" : "#000000")} onchange={e => set("colour", e.target.value)}></div>{/if}
    <div class="set"><span>Its sound</span>{#if now.sound}<button class="tool" title="Without a sound" aria-label="Without a sound" onclick={() => set("sound", "")}><Icon name="close" size={16} /></button>{:else}<button class="quiet strong" onclick={() => pick(true, heard, { first: "whoosh", at: c.start })}>Choose one</button>{/if}</div>
  {/if}
  <button class="quiet all" onclick={everywhere}>Use it for every join</button>
</div>
<p>{byHand} of {Math.max(0, row.length - 1)} joins are set by hand</p>

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 14px 14px 12px; background: none; height: auto; }
  b { font: 600 17px var(--head); display: block; } small { color: var(--dim); font-size: 14px; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .box { flex: 1; overflow-y: auto; padding: 4px 14px; display: grid; align-content: start; gap: 8px; }
  .show { position: relative; flex: none; width: 112px; height: 63px; border-radius: 10px; overflow: hidden; background: #000; } .show i { position: absolute; inset: 0; background: center / cover no-repeat; }
  .tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 5px; } .tiles button { border-radius: 10px; background: var(--raised); font-size: 13px; font-weight: 500; color: var(--dim); height: 32px; padding: 0; min-height: 0; }
  .tiles button:hover, .tiles [aria-pressed="true"] { color: var(--text); } .tiles [aria-pressed="true"] { box-shadow: inset 0 0 0 2px var(--marigold); }
  .sides { justify-content: space-between; } .sides button { flex: 1; display: grid; place-items: center; } .sides i { display: grid; } .up { rotate: 90deg; } .right { rotate: 180deg; } .down { rotate: -90deg; }
  .set { display: flex; align-items: center; justify-content: space-between; min-height: 36px; } input[type="color"] { width: 44px; height: 28px; padding: 0; border: 0; border-radius: 8px; background: none; cursor: pointer; }
  .all { justify-self: start; margin-left: -8px; } p { color: var(--dim); font-size: 14px; margin: 0; padding: 8px 16px 14px; }
</style>
