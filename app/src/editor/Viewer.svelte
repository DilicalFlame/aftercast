<script>
  // One file looked at over the picture, with an in and an out of its own: what is good of it
  // is marked here, then put in by the keys or dragged, as picture, sound or both.
  import { onMount } from "svelte";
  import { can, hint } from "../ui/actions.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import { audio, clock, ui } from "./core.svelte.js";
  import { PAINT, seq, sync, tlx } from "./seq.svelte.js";
  import { everyFrame } from "./frames.js";
  import { wrapped, shape } from "./seq/reading.js";
  import { makePiece, put, say, setMarks, shelf, urlOf } from "./files.svelte.js";

  const STAR = ["star-one", "star-two", "star-three", "star-four", "star-five"];
  let v = $derived(ui.viewer), f = $derived(shelf.files.find(x => x.key === v.f.key) ?? v.f); // as it is now: its stars, how it is read
  let pace = $derived(f.reading?.pace ?? 1), start = $derived(f.start ?? 0), len = $derived(f.len ?? 0), runs = $derived(["video", "audio"].includes(f.kind));
  let el = $state(), heard = $state(), at = $state(ui.viewer.at), playing = $state(false), speed = $state(1); // below 0: backwards
  let fps = $derived(f.fps ? f.fps * pace : seq()?.fps || 30);
  const go = t => { at = Math.max(0, Math.min(len, t)); if (el) el.currentTime = start + at * pace; };
  const play = (to = !playing) => { if (!runs) return; if (to && at > len - 0.02) go(v.from ?? 0); if (to) audio.pause(); playing = to; if (!to) speed = 1; };
  const shuttle = way => () => { speed = playing && Math.sign(speed) === way ? Math.max(-4, Math.min(4, speed * 2)) : way; playing = true; audio.pause(); };
  const edge = end => setMarks(...(end ? [v.from != null && v.from >= at ? null : v.from, Math.min(len, at + 1 / fps)] : [at, v.to != null && v.to <= at ? null : v.to])); // the frame that is seen is the last of it
  const star = n => () => say(f.key, { stars: f.stars === n ? null : n });
  const close = () => { ui.viewer = null; };
  let last = 0;
  function step() {
    const now = performance.now(), dt = (now - last) / 1000; last = now;
    if (!audio.paused && playing) play(false); // the video plays now
    if (!el || el.readyState < 1) return;
    if (playing && speed < 0) { if (!el.seeking) go(at + speed * dt); if (at <= 0) play(false); if (!el.paused) el.pause(); return true; }
    if (playing) {
      if (el.paused) el.play().catch(() => (playing = false));
      const r = Math.min(16, speed * pace); if (Math.abs(el.playbackRate - r) > 0.001) el.playbackRate = r;
      at = (el.currentTime - start) / pace;
      if (at >= len - 0.01) { play(false); go(len); }
    } else if (!el.paused) el.pause();
    if (heard) sync(heard, el.currentTime, playing, speed * pace / (ui.rate || 1));
    return playing;
  }
  onMount(() => {
    const ends = [everyFrame(step), can("viewer", {
      play: () => play(), "play-toggle": () => play(), faster: shuttle(1), backwards: shuttle(-1), "frame-back": () => { play(false); go(at - 1 / fps); }, "frame-on": () => { play(false); go(at + 1 / fps); },
      "second-back": () => go(at - 1), "second-on": () => go(at + 1), "to-start": () => go(0), "to-end": () => go(len), "from-here": () => edge(0), "to-here": () => edge(1), "marks-forget": () => setMarks(null, null),
      piece: [() => makePiece(), () => runs], ...Object.fromEntries(STAR.map((id, i) => [id, star(i + 1)])), "let-go": close,
    })];
    return () => ends.forEach(e => e());
  });
  // Pressed anywhere else, the keys are the video's again.
  const front = e => { if (ui.viewer) { const own = !!e.target.closest?.(".viewer"); if (ui.viewer.front !== own) ui.viewer.front = own; } };

  let strip = $state();
  const x = t => (len ? (t / len) * 100 : 0);
  function slide(e, what) { // the playhead, or one of the marks
    if (e.button) return; e.stopPropagation(); e.preventDefault(); play(false);
    const r = strip.getBoundingClientRect(), to = ev => { const t = Math.max(0, Math.min(len, ((ev.clientX - r.left) / r.width) * len)); if (what === "in") setMarks(Math.min(t, (v.to ?? len) - 1 / fps), v.to); else if (what === "out") setMarks(v.from, Math.max(t, (v.from ?? 0) + 1 / fps)); go(t); };
    to(e); addEventListener("pointermove", to); addEventListener("pointerup", () => removeEventListener("pointermove", to), { once: true });
  }
  const carry = part => e => { const it = { ...f, from: v.from ?? undefined, to: v.to ?? undefined, part, ...(part === "sound" ? { kind: "audio" } : {}) }; tlx.carried = it; e.dataTransfer.setData("application/x-import", JSON.stringify(it)); };
  const end = () => (tlx.carried = null);
  const MINE = [["", "film", "picture and sound"], ["picture", "pic", "its picture alone"], ["sound", "music", "its sound alone"]];
</script>

<svelte:window onpointerdowncapture={front} />
<div class="viewer" class:front={v.front} role="group" aria-label="The file {f.name}">
  <div class="see">
    <!-- svelte-ignore a11y_media_has_caption -->
    <div class="box" style={wrapped({ ...f, read: f.reading, squeeze: f.read?.pixel ? f.read.pixel / (f.pixel ?? 1) : 1 }) ? "container-type:size;" + shape({ ...f, read: f.reading }) : ""}>
      {#if f.kind === "video"}<video bind:this={el} src={urlOf(f)} muted={f.reading?.sound != null} preload="auto" disablepictureinpicture style={wrapped({ read: f.reading, squeeze: f.read?.pixel ? f.read.pixel / (f.pixel ?? 1) : 1 })} onloadedmetadata={() => go(at)} onclick={() => play()}></video>
      {:else if f.kind === "audio"}<Icon name="music" size={56} /><audio bind:this={el} src={urlOf(f)} preload="auto" onloadedmetadata={() => go(at)}></audio>
      {:else}<img src={urlOf(f)} alt="" style={wrapped({ read: f.reading })}>{/if}
    </div>
    {#if f.reading?.sound != null}<audio bind:this={heard} src="media/heard?key={encodeURIComponent(f.key)}&n={f.reading.sound}" preload="auto"></audio>{/if}
    <span class="name" title={f.name}>{f.name}</span>
    <button class="tool x" title="Close{hint("let-go")}" aria-label="Close" onclick={close}><Icon name="close" size={18} /></button>
    <span class="stars" role="group" aria-label="Stars">{#each [1, 2, 3, 4, 5] as n}<button class:on={f.stars >= n} title="{n} of five{hint(STAR[n - 1])}" aria-label="{n} stars" onclick={star(n)}>★</button>{/each}{#if f.colour}<i style:background={PAINT[f.colour]}></i>{/if}</span>
  </div>
  {#if runs}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="strip" bind:this={strip} onpointerdown={e => slide(e)}>
    {#if v.from != null || v.to != null}<i class="part" style:left="{x(v.from ?? 0)}%" style:width="{x((v.to ?? len) - (v.from ?? 0))}%"></i>{/if}
    {#each f.pieces ?? [] as p (p.id)}<i class="piece" title={p.words} style:left="{x(p.from)}%" style:width="{x(p.to - p.from)}%"></i>{/each}
    {#if v.from != null}<b class="end" style:left="{x(v.from)}%" title="Where it begins. Drag it" onpointerdown={e => slide(e, "in")}></b>{/if}
    {#if v.to != null}<b class="end out" style:left="{x(v.to)}%" title="Where it ends. Drag it" onpointerdown={e => slide(e, "out")}></b>{/if}
    <i class="now" style:left="{x(at)}%"></i>
  </div>
  {/if}
  <div class="bar">
    {#if runs}
      <b class="time">{clock(at, 2)}</b>
      <button class="tool" title="Begins here{hint("from-here")}" aria-label="Begins here" onclick={() => edge(0)}><span class="br">[</span></button>
      <button class="go" title="Play or pause{hint("play")}" aria-label={playing ? "Pause" : "Play"} onclick={() => play()}><Icon name={playing ? "pause" : "play"} size={18} /></button>
      <button class="tool" title="Ends here{hint("to-here")}" aria-label="Ends here" onclick={() => edge(1)}><span class="br">]</span></button>
      <button class="tool" title="Give this part a name{hint("piece")}" aria-label="Give this part a name" onclick={makePiece}><Icon name="cut" size={18} /></button>
    {/if}
    <span class="grow"></span>
    {#each f.kind === "video" && f.sound ? MINE : [["", f.kind === "audio" ? "music" : "film", "it"]] as [part, icon, name]}<span class="drag" draggable="true" role="button" tabindex="-1" title="Drag {name} onto the timeline" ondragstart={carry(part || undefined)} ondragend={end}><Icon name={icon} size={17} /></span>{/each}
    <button class="btn small raised bare" title="What is there gives way{hint("put-over")}" onclick={() => put(false)}>Overwrite</button>
    <button class="btn small next bare" title="What follows makes room{hint("put-in")}" onclick={() => put(true)}>Insert</button>
  </div>
</div>

<style>
  .viewer { position: absolute; inset: 0; z-index: 7; display: grid; grid-template-rows: minmax(0, 1fr) auto 46px; gap: 6px; background: var(--page); }
  .see { position: relative; min-height: 0; border-radius: 16px; overflow: hidden; background: #000; color: #f6f5f2; display: grid; place-items: center; } .see::after { content: ""; position: absolute; inset: 0; border: 2px solid transparent; border-radius: inherit; pointer-events: none; } .front .see::after { border-color: var(--marigold); }
  .box { position: relative; width: 100%; height: 100%; display: grid; place-items: center; } .box[style*="aspect"] { width: auto; max-width: 100%; } video, img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .name { position: absolute; left: 10px; bottom: 10px; max-width: 55%; padding: 2px 9px; border-radius: 9px; background: #101011; font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .x { position: absolute; right: 10px; top: 10px; background: #101011; color: #f6f5f2; }
  .stars { position: absolute; right: 10px; bottom: 10px; display: flex; align-items: center; padding: 0 6px; border-radius: 9px; background: #101011; } .stars button { padding: 1px 3px; font-size: 16px; color: #ffffff47; } .stars .on { color: var(--marigold); } .stars i { width: 10px; height: 10px; border-radius: 50%; margin: 0 4px; }
  .strip { position: relative; height: 26px; border-radius: 9px; background: var(--panel); cursor: pointer; touch-action: none; } .strip i, .strip b { position: absolute; top: 0; bottom: 0; }
  .part { background: color-mix(in srgb, var(--marigold) 28%, transparent); } .piece { top: auto !important; height: 4px; background: var(--sky); border-radius: 2px; } .now { width: 2px; margin-left: -1px; background: var(--text); pointer-events: none; }
  .end { width: 9px; background: var(--marigold); border-radius: 4px 0 0 4px; cursor: ew-resize; } .out { translate: -100% 0; border-radius: 0 4px 4px 0; }
  .bar { display: flex; align-items: center; gap: 6px; min-width: 0; overflow: hidden; container-type: inline-size; } .time { font: 700 18px var(--head); font-variant-numeric: tabular-nums; min-width: 84px; } .grow { flex: 1; } .br { font: 700 19px var(--ui); }
  .go { width: 38px; height: 38px; flex: none; border-radius: 50%; background: var(--text); color: var(--page); display: grid; place-items: center; }
  .drag { flex: none; width: 36px; height: 36px; display: grid; place-items: center; border: 1.5px dashed var(--line); border-radius: 11px; color: var(--dim); cursor: grab; } .drag:hover { color: var(--text); }
  @container (max-width: 500px) { .drag { display: none; } }
</style>
