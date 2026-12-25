<script>
  // Motion: the project's animations (ai/motion/<name>). The page plays here in a sandboxed
  // frame, told which moment to draw; a click on a still frame pins a note there; notes and
  // the storyboard's approval go to Claude, who builds; drafts and renders run as the job.
  import { onDestroy } from "svelte";
  import Chat from "./Chat.svelte";
  import { app, api, fail, sendAsk, start, canAsk } from "./core.svelte.js";

  let list = $state.raw([]), name = $state(localStorage.getItem("motion") || "");
  let cur = $derived(list.find(m => m.name === name) || list[0]);
  let show = $state("page"); // the page, the storyboard, or a render's file name
  let info = $state(null), err = $state(""); // what the page reported: size, total, events
  let t = $state(0), playing = $state(false), side = $state("notes");
  let notes = $state([]), frame = $state(), box = $state({ w: 0, h: 0 });
  let job = $derived(app.job), busy = $derived(!!job?.running);

  const load = async () => { try { list = await api("api/motion"); } catch (e) { fail(e); } };
  $effect(() => { if (!busy) load(); }); // a render or Claude's work ended: what it made shows
  $effect(() => { if (cur) { localStorage.setItem("motion", cur.name); notes = structuredClone(cur.notes ?? []); } });
  // A Blender scene has no page to play: its newest render shows.
  $effect(() => { if (cur && !cur.page && show === "page") show = cur.renders[0]?.file ?? "none"; });
  let src = $derived(cur?.page && `motion/${encodeURIComponent(cur.name)}/index.html?t=0&v=${cur.at}`);
  $effect(() => { src; info = null; err = ""; t = 0; pause(); });

  const draw = at => frame?.contentWindow?.postMessage({ t: at }, "*");
  function message(e) {
    if (e.source !== frame?.contentWindow) return;
    if (e.data?.ready) { info = e.data; draw(t); } else if (e.data?.error) err = e.data.error;
  }
  $effect(() => { if (info) draw(t); });

  // Playing: the voice and the mixed sound are the clock when there are any.
  let sounds = [], raf = 0, t0 = 0;
  function play() {
    if (!info) return;
    if (t >= info.total - 0.01) t = 0;
    sounds = [cur.voice && "voice.m4a", cur.sound && `out/sound.wav?v=${cur.sound}`].filter(Boolean)
      .map(s => Object.assign(new Audio(`motion/${encodeURIComponent(cur.name)}/${s}`), { currentTime: t }));
    sounds.forEach(a => a.play().catch(() => {}));
    t0 = performance.now() - t * 1000; playing = true;
    const tick = () => {
      const at = sounds[0] && !sounds[0].paused ? sounds[0].currentTime : (performance.now() - t0) / 1000;
      if (at >= info.total) { t = info.total; return pause(); }
      t = at; raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
  }
  function pause() { cancelAnimationFrame(raf); sounds.forEach(a => a.pause()); sounds = []; playing = false; }
  onDestroy(pause);
  const seek = at => { if (playing) pause(); t = Math.max(0, Math.min(info?.total ?? 0, at)); };
  function keys(e) {
    if (e.target.closest("input, textarea, select")) return;
    if (e.key === " ") { e.preventDefault(); playing ? pause() : play(); }
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); seek(t + (e.key === "ArrowLeft" ? -1 : 1) / (e.shiftKey ? 5 : 25)); }
  }

  // The frame scaled to fit its place.
  let k = $derived(info ? Math.min(box.w / info.size[0], box.h / info.size[1]) || 0 : 0);
  let near = n => Math.abs(n.t - t) < 0.02;
  const saveNotes = async () => { try { list = await api("api/motion/notes", { name: cur.name, notes: $state.snapshot(notes) }); } catch (e) { fail(e); } };
  function pin(e) {
    if (!info || playing) return;
    const r = e.currentTarget.getBoundingClientRect();
    notes.push({ t: +t.toFixed(2), x: Math.round((e.clientX - r.left) / k), y: Math.round((e.clientY - r.top) / k), text: "" });
    side = "notes";
    requestAnimationFrame(() => [...document.querySelectorAll(".mnote input")].at(-1)?.focus());
  }
  const askName = () => ({ motion: cur.name });
  function sendNotes() {
    const said = notes.filter(n => n.text.trim());
    if (!said.length) return;
    const [w, h] = info?.size ?? [1920, 1080];
    sendAsk(`Notes on frames of this animation (seconds; pixels of the ${w}x${h} stage):\n` +
      said.map((n, i) => `${i + 1}. at ${n.t.toFixed(2)} s, (${n.x}, ${n.y}): ${n.text.trim()}`).join("\n") +
      `\nLook at each with \`aftercast motion still\`, change the page, then a sheet, then a draft.`, askName());
    notes = []; saveNotes(); side = "chat";
  }
  function approve() { sendAsk("The storyboard is approved. Build it, look at a sheet, then render a draft.", askName()); side = "chat"; }
  const run = what => start("api/motion/run", { name: cur.name, what });
  const clock = s => `${Math.floor(s / 60)}:${(s % 60).toFixed(2).padStart(5, "0")}`;
</script>

<svelte:window onmessage={message} onkeydown={keys} />
<section class="old" id="motion">
  <div class="vlist">
    <div class="vrows">
      {#each list as m (m.name)}
        <button class="vrow" aria-current={m === cur} onclick={() => { name = m.name; show = "page"; }}>
          {#if m.board}<img src="motion/{encodeURIComponent(m.name)}/out/storyboard.jpg?v={m.board}" alt="">{:else}<span class="ph"></span>{/if}
          <span><b>{m.name}</b><small>{m.renders.length ? m.renders.length + (m.renders.length > 1 ? " renders" : " render") : m.board ? "storyboard" : ""}{m.notes.length ? ` · ${m.notes.length} ${m.notes.length > 1 ? "notes" : "note"}` : ""}</small></span>
        </button>
      {:else}<div class="empty">None yet. Ask Claude for an animation.</div>{/each}
    </div>
  </div>

  <div class="mstage">
    {#if cur}
      <div class="tabs" role="tablist">
        {#if cur.page}<button role="tab" aria-selected={show === "page"} onclick={() => (show = "page")}>Page</button>{/if}
        {#if cur.board}<button role="tab" aria-selected={show === "board"} onclick={() => { pause(); show = "board"; }}>Storyboard</button>{/if}
        {#each cur.renders as r (r.file)}<button role="tab" aria-selected={show === r.file} onclick={() => { pause(); show = r.file; }}>{r.file}</button>{/each}
      </div>
      <div class="mview" bind:clientWidth={box.w} bind:clientHeight={box.h}>
        {#if show === "board"}
          <img class="fit" src="motion/{encodeURIComponent(cur.name)}/out/storyboard.jpg?v={cur.board}" alt="Storyboard">
        {:else if show === "none"}<div class="empty">Blender scene. Draft to see it move.</div>
        {:else if show.endsWith(".mov")}<div class="empty">Transparent (ProRes 4444): browsers do not play it. <a href="motion/{encodeURIComponent(cur.name)}/out/{encodeURIComponent(show)}" download>The file</a></div>
        {:else if show !== "page"}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video class="fit" controls src="motion/{encodeURIComponent(cur.name)}/out/{encodeURIComponent(show)}?v={cur.renders.find(r => r.file === show)?.at}"></video>
        {/if}
        <div class="mframe" hidden={show !== "page"} style:width="{(info?.size[0] ?? 0) * k}px" style:height="{(info?.size[1] ?? 0) * k}px">
          <iframe bind:this={frame} {src} title="The animation" sandbox="allow-scripts" style:transform="scale({k})"
            style:width="{info?.size[0] ?? 1920}px" style:height="{info?.size[1] ?? 1080}px"></iframe>
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="pins" class:live={!playing} title={playing ? "" : "Click to pin a note on this frame"} onclick={pin}>
            {#each notes as n, i}{#if near(n)}<i style:left="{n.x * k}px" style:top="{n.y * k}px">{i + 1}</i>{/if}{/each}
          </div>
        </div>
        {#if show === "page" && err}<div class="empty bad">{err}</div>{:else if show === "page" && !info}<div class="empty">Loading</div>{/if}
      </div>
      {#if show === "page" && info}
        <div class="mbar">
          <button class="ib" aria-label={playing ? "Pause" : "Play"} title="{playing ? 'Pause' : 'Play'} (Space)" onclick={() => (playing ? pause() : play())}>
            <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor">{#if playing}<path d="M4 3h3v10H4zM9 3h3v10H9z" />{:else}<path d="M4 2.5l9 5.5-9 5.5z" />{/if}</svg></button>
          <span class="mono">{clock(t)}</span>
          <div class="mtrack">
            <input type="range" min="0" max={info.total} step="0.01" value={t} aria-label="Time" oninput={e => seek(+e.target.value)}>
            {#each info.events as ev}<i class="beat" style:left="{(ev.t / info.total) * 100}%" title="{ev.name} {ev.t.toFixed(2)} s"></i>{/each}
            {#each notes as n, i}<i class="nmark" style:left="{(n.t / info.total) * 100}%" title="Note {i + 1}"></i>{/each}
          </div>
          <span class="mono dim">{clock(info.total)}</span>
        </div>
      {/if}
      <div class="vfoot">
        {#if cur.page}<button class="btn small" disabled={busy} title="Draw the storyboard again from storyboard.json" onclick={() => run("board")}>Storyboard</button>{/if}
        <button class="btn small" disabled={busy || !cur.board || !canAsk()} title="Tell Claude the storyboard is approved: it builds the animation" onclick={approve}>Approve</button>
        <span class="grow"></span>
        <button class="btn small" disabled={busy} title={cur.page ? "A quick render at half size" : "A quick render at half size, in EEVEE"} onclick={() => run("draft")}>Draft</button>
        <button class="btn small primary" disabled={busy} title="The full render" onclick={() => run("render")}>Render</button>
      </div>
    {:else}<div class="empty"></div>{/if}
  </div>

  <div class="vright">
    <div class="tabs" role="tablist">{#each [["notes", "Notes"], ["chat", "Chat"]] as [s, label]}<button role="tab" aria-selected={side === s} onclick={() => (side = s)}>{label}{#if s === "notes" && notes.length}<span class="n">{notes.length}</span>{/if}</button>{/each}</div>
    <div class="pane mnotes" hidden={side !== "notes"}>
      {#each notes as n, i}
        <div class="mnote">
          <button class="tx mono" title="Go to this frame" onclick={() => { show = "page"; seek(n.t); }}>{i + 1} · {n.t.toFixed(2)}</button>
          <input type="text" aria-label="Note {i + 1}" placeholder="What to change here" bind:value={n.text} onchange={saveNotes}>
          <button class="tx" aria-label="Remove note {i + 1}" title="Remove" onclick={() => { notes.splice(i, 1); saveNotes(); }}>×</button>
        </div>
      {:else}<div class="empty">Pause on a frame and click it to pin a note.</div>{/each}
      {#if notes.length}<div class="row"><button class="btn small primary" disabled={busy || !canAsk() || !notes.some(n => n.text.trim())} title="Send the notes to Claude" onclick={sendNotes}>Send</button></div>{/if}
    </div>
    <div class="pane chat" class:away={side !== "chat"}><Chat about={() => cur && { motion: cur.name }} /></div>
  </div>
</section>
