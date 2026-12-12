<script>
  // The program monitor: the timeline at the playhead, drawn live (pictures, their moves, the
  // transitions as near as a page can, overlays, and the sound clips heard), or the rendered
  // preview played in step with the edit. With nothing on the timeline of a voice recording:
  // an empty storyboard to start from.
  import { onMount } from "svelte";
  import { app, ui, audio, toEdit, lineAt, clock, doing } from "./core.svelte.js";
  import { tlx, setMode, laid, scenesTrack, trans, moved, media, planBoard, fill, preview, showClip, keyed, clipUrl } from "./seq.svelte.js";

  let { base = false } = $props(); // the recording's own picture shows under it
  let Q = $derived(app.Q), job = $derived(app.job);
  let clips = $derived(Q?.seq.clips ?? []);
  let scenes = $derived(Q?.board?.scenes ?? []);
  let te = $state(0); // the playhead, in seconds of the edit
  // The rendered preview only while it is the timeline as it stands: a change made since is
  // heard and seen live until it is rendered again.
  let rendered = $derived(!!Q?.preview.at && !Q.preview.stale && tlx.mode !== "live" && !tlx.try);
  let busy = $derived(job?.running && ["assistant", "fill", "preview"].includes(job.kind) ? job : null);

  /* ---- what shows at the playhead ---- */
  let layers = $derived.by(() => {
    if (!Q || rendered) return [];
    const out = [], scene = scenesTrack();
    for (const t of [...Q.seq.tracks].reverse()) {
      if (t.kind !== "video" || t.off) continue;
      const list = laid(t.id), i = list.findIndex(x => te >= x.a && te < x.b);
      if (i < 0) continue;
      const cur = list[i], tr = t.id === scene ? trans(cur.c.into) : null, prev = i > 0 && list[i - 1].b >= cur.a - 0.05 ? list[i - 1] : null;
      const q = tr && prev && te < cur.a + tr.d ? (te - cur.a) / tr.d : 1;
      const tail = t.id === scene && list[i + 1] ? trans(list[i + 1].c.into)?.d ?? 0 : 0;
      if (q < 1) out.push({ ...prev, key: prev.c.id, role: "out", q, tr, scene: true, p: (te - prev.a) / (prev.b - prev.a + tr.d) });
      out.push({ ...cur, key: cur.c.id, role: "in", q, tr, scene: t.id === scene, p: (te - cur.a) / (cur.b - cur.a + tail) });
    }
    return out;
  });
  // How a layer looks in the middle of a transition (q from 0 to 1).
  function look(l) {
    const c = l.c, m = moved(c.move, Math.max(0, Math.min(1, l.p)));
    let tx = "", op = 1, clip = "", blur = 0;
    const t = l.tr, q = l.q, inn = l.role === "in";
    if (t && q < 1) {
      const side = { left: [100, 0], right: [-100, 0], up: [0, 100], down: [0, -100] }[t.dir] ?? [100, 0];
      const k = inn ? 1 - q : -q;
      if (["whip", "push", "cover"].includes(t.kind) && (inn || t.kind !== "cover")) tx = `translate(${side[0] * k}%, ${side[1] * k}%)`;
      else if (t.kind === "reveal" && !inn) tx = `translate(${-side[0] * q}%, ${-side[1] * q}%)`;
      if (t.kind === "whip") blur = Math.sin(q * Math.PI) * 9;
      if (t.kind === "zoom") { tx = inn ? `scale(${1.6 - 0.6 * q})` : `scale(${1 + 0.6 * q})`; op = inn ? q : 1 - q; }
      if (["flash", "dip"].includes(t.kind)) op = inn ? +(q >= 0.5) : +(q < 0.5);
      if (["dissolve", "blur", "slice", "wipe"].includes(t.kind) && inn) { op = q; blur = t.kind === "blur" ? (1 - q) * 10 : 0; }
      if (t.kind === "iris" && inn) clip = `circle(${q * 75}% at 50% 50%)`;
    }
    if (!l.scene) { // an overlay: its fades, and its opacity at this key
      const a = l.a, b = l.b, fi = c.fade_in || 0, fo = c.fade_out || 0;
      op *= keyed(c, te - a).opacity * Math.min(1, fi ? (te - a) / fi : 1, fo ? (b - te) / fo : 1);
    }
    return { outer: `${tx}`, inner: m, op, clip, blur };
  }
  let flash = $derived.by(() => { // white or black over the frame, at the middle of a flash or a dip
    const l = layers.find(x => x.tr && x.q < 1 && ["flash", "dip"].includes(x.tr.kind));
    return l ? { c: l.tr.kind === "flash" ? "#fff" : "#000", a: 1 - Math.abs(2 * l.q - 1) } : null;
  });
  const place = l => { // where an overlay is, at its keys
    const c = l.c; if (!c.place && !c.keys?.length) return "inset:0";
    const p = c.place ?? [0, 0, 1, 0], k = keyed(c, te - l.a);
    return `left:${k.x * 100}%;top:${k.y * 100}%;width:${p[2] * 100}%;${p[3] ? `height:${p[3] * 100}%` : ""}`;
  };

  /* ---- keeping videos and sounds in step with the playhead ---- */
  let stage = $state(), pv = $state();
  const sounds = new Map(); // what a clip plays: its player, level and place
  // Through Web Audio, so a level above 1 and a place between the speakers are heard as exported.
  let sound;
  function player(url) {
    sound ??= new AudioContext();
    const a = new Audio(url), pan = sound.createStereoPanner(), gain = sound.createGain();
    a.preload = "auto"; sound.createMediaElementSource(a).connect(pan).connect(gain).connect(sound.destination);
    return { a, pan: pan.pan, gain: gain.gain };
  }
  onMount(() => {
    let id; const loop = () => { id = requestAnimationFrame(loop); step(); };
    loop();
    return () => { cancelAnimationFrame(id); for (const p of sounds.values()) p.a.pause(); sounds.clear(); sound?.close(); };
  });
  function step() {
    const now = toEdit(audio.currentTime), playing = !audio.paused && ui.view === "edit";
    const vol = rendered ? 1 : Math.min(1, Q?.seq.voice ?? 1); if (Math.abs(audio.volume - vol) > 0.001) audio.volume = vol;
    if (Math.abs(now - te) > 0.001) te = now;
    if (rendered && pv) sync(pv, now, playing);
    for (const v of stage?.querySelectorAll("video[data-at]") ?? []) sync(v, +v.dataset.from + (now - +v.dataset.at), playing);
    // Sounds of the sound tracks, while they are under the playhead.
    const on = new Set();
    if (Q && !rendered) for (const t of Q.seq.tracks) {
      if (t.kind !== "audio" || t.off) continue;
      for (const x of laid(t.id)) {
        if (now < x.a || now >= x.b) continue;
        const url = clipUrl(x.c);
        on.add(url);
        let p = sounds.get(url);
        if (!p) sounds.set(url, (p = player(url)));
        const a = p.a;
        if (playing && sound.state === "suspended") sound.resume();
        // Its level, its track's, against the voice's (a voice above 1 is heard as the rest lower).
        const tr = t.gain ?? 1, v = Q.seq.voice ?? 1;
        const s = audio.currentTime, line = app.P.chunks[lineAt(s) - 1], speaking = line && !line.cut && s < line.e + 0.5;
        const k = now - x.a, len = x.b - x.a, ease = (f, min) => Math.max(min, Math.min(f ?? 0, len / 2));
        const fade = Math.max(0, Math.min(1, k / ease(x.c.fade_in, 0.01), (len - k) / ease(x.c.fade_out, 0.02)));
        a.loop = !!x.c.loop; p.pan.value = Math.max(-1, Math.min(1, x.c.pan ?? 0));
        p.gain.value = Math.max(0, ((x.c.gain ?? 1) * tr * (x.c.duck && speaking ? 0.55 : 1) * fade) / Math.max(1, v));
        let want = (x.c.from || 0) + (now - x.a); if (a.loop && a.duration) want %= a.duration;
        sync(a, want, playing);
      }
    }
    for (const [k, p] of sounds) if (!on.has(k) && !p.a.paused) p.a.pause();
  }
  function sync(el, t, playing) {
    if (el.readyState < 1) return;
    if (playing) { if (el.paused) { el.currentTime = Math.max(0, t); el.play().catch(() => {}); } else if (Math.abs(el.currentTime - t) > 0.3) el.currentTime = Math.max(0, t); }
    else { if (!el.paused) el.pause(); if (Math.abs(el.currentTime - t) > 0.04 && !el.seeking) el.currentTime = Math.max(0, t); }
  }
</script>

<div class="stage" class:base bind:this={stage}>
  {#if rendered}
    <video class="pv" bind:this={pv} src="/media/preview?v={Q.preview.at}" muted preload="auto" disablepictureinpicture></video>
  {:else}
    {#each layers as l (l.key + l.role)}
      {@const s = look(l)}
      {@const tried = tlx.try?.id === l.c.id ? tlx.try.asset : null}
      {@const m = tried ? { kind: tried.kind, from: tried.start || 0, found: true } : media(l.c)}
      {@const src = tried ? `/asset/file/${tried.id}` : clipUrl(l.c)}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="layer" class:over={!l.scene} class:boxed={!!l.c.place?.[3]} class:text={!!l.c.text} style={l.scene ? "inset:0" : place(l)} style:transform={s.outer} style:opacity={s.op} style:clip-path={s.clip || null} style:filter={s.blur ? `blur(${s.blur}px)` : null} ondblclick={() => showClip(l.c.id)}>
        {#if l.c.fit === "contain" && m?.kind !== "audio"}<img class="bg" src={tried ? `/asset/thumb/${tried.id}` : src} alt="" />{/if}
        {#if l.c.text}
          <div class="title">{#each l.c.text.trim().split("\n") as line}<p>{line}</p>{/each}</div>
        {:else if m?.kind === "video"}
          <video {src} data-at={l.a} data-from={(m.from || 0) + (tried ? 0 : l.c.from || 0)} muted preload="auto" style:transform={s.inner} class:whole={l.c.fit === "contain"} disablepictureinpicture></video>
        {:else if m}
          <img {src} alt="" style:transform={s.inner} class:whole={l.c.fit === "contain" || !l.scene} />
        {/if}
      </div>
    {/each}
    {#if flash}<div class="flash" style:background={flash.c} style:opacity={flash.a}></div>{/if}
  {/if}
  {#if !clips.length && !base}
    <div class="board0">
      <div class="frames" aria-hidden="true">{#each Array(6) as _, i}<i class:on={scenes.length > i}></i>{/each}</div>
      {#if busy}
        <p>{busy.kind === "assistant" ? "Claude is planning the storyboard" : busy.kind === "fill" ? doing(busy) : "Rendering the preview"}</p>
      {:else if scenes.length}
        <button class="btn primary" onclick={() => fill()}>Find pictures for {scenes.length} scenes</button>
        <button class="tx" onclick={planBoard}>Plan again</button>
      {:else}
        <button class="btn primary" title="Claude plans a scene for every thought, with transitions, sounds and music, and lays them on the timeline" onclick={planBoard}>Plan the storyboard</button>
      {/if}
    </div>
  {/if}
</div>
<div class="stagebar">
  <div class="seg" aria-label="What the monitor shows">
    <button aria-pressed={!rendered} title="Drawn live from the timeline as you edit" onclick={() => setMode("live")}>Live</button>
    <button aria-pressed={rendered} disabled={!Q?.preview.at} title={!Q?.preview.at ? "Render a preview first" : Q.preview.stale ? "The preview is older than the timeline: click to render it again" : "The rendered preview"} onclick={() => { setMode("rendered"); if (Q.preview.stale && !job?.running) preview(); }}>Rendered{#if Q?.preview.stale && Q?.preview.at}<i class="dot"></i>{/if}</button>
  </div>
  <span class="grow"></span>
  {#if clips.length}
    <button class="tx" disabled={job?.running} title="Render the timeline small and quick, to watch it as it will be" onclick={preview}>{Q?.preview.at ? "Render again" : "Render preview"}</button>
  {/if}
</div>
