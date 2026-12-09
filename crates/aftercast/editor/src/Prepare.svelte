<script>
  // Prepare: what runs on the recording before it can be edited. Every step shows where it
  // stands, also while the steps run.
  import { app, ui, clock, esc, api, fail, apply, change, toast, start, stop, setting, canContinue, startAgain, canAsk } from "./core.svelte.js";

  let P = $derived(app.P), S = $derived(app.S), A = $derived(app.A), job = $derived(app.job);
  let clips = $derived(P.clips || []);
  let going = $derived(!!job?.running && job.kind === "prepare");
  let at = $derived(going ? job.label : null); // the step at work
  let halted = $derived(!job?.running && !!job?.stopped && job.kind === "prepare");
  let where = $derived(Object.fromEntries(S.steps.map(x => [x.name, x.state])));
  const TEXT = { off: "off", failed: "failed", done: "done", stale: "to run", going: "running" };
  function stand(names) { // of a card: of the pipeline's steps it stands for
    if (names.includes(at)) return "going";
    const got = names.map(n => where[n]);
    if (got.every(x => x === "off")) return "off";
    if (got.includes("failed")) return "failed";
    return got.every(x => x === "done" || x === "off") ? "done" : "stale";
  }
  const LINES = ["pauses", "chunks"];
  let lines = $derived(LINES.includes(at) ? ["going", "running"] : S.lines ? (S.lines.stale ? ["stale", "out of date"] : ["done", S.lines.count + " lines"]) : ["stale", "not found yet"]);
  // The steps with nothing to choose.
  const ALSO = [["git", "commits"], ["silence", "silences"], ["activity", "activity"], ["segments", "chapters"], ["secrets", "secrets"], ["index", "index"], ["library", "library"]];
  const ALSO_NAMES = ALSO.map(x => x[0]);

  let pm = $derived(S.pauses.max_s == null ? "keep" : S.pauses.speed ? "fast" : "short");
  let pmax = $state(0.6), pspeed = $state(4), newkey = $state(""), over = $state(false), picker;
  $effect(() => { pmax = S.pauses.max_s ?? 0.6; pspeed = S.pauses.speed ?? 4; });
  async function pauses(mode = pm) {
    const body = { max_s: mode === "keep" ? null : +pmax, speed: mode === "fast" ? +pspeed : null };
    try { apply(await api("/api/pauses", body)); app.S = { ...app.S, pauses: body }; } catch (e) { fail(e); }
  }
  async function loudness() {
    const lufs = S.loudness == null ? -16 : null;
    try { apply(await api("/api/loudness", { lufs })); app.S = { ...app.S, loudness: lufs }; } catch (e) { fail(e); }
  }
  const keys = body => api("/api/keys", body).then(s => { app.S = s; newkey = ""; }, fail);
  const online = on => setting({ online: on, ...(on && !S.online_models.includes(S.model) ? { model: S.online_models[0] } : {}) });
  async function addClips(files) { // each file goes into the project, after the clips it has
    for (const f of files) {
      toast("Adding " + esc(f.name), false, 600000);
      try {
        const r = await fetch("/api/clips?name=" + encodeURIComponent(f.name), { method: "POST", headers: { "x-aftercast": "1" }, body: f });
        if (!r.ok) throw new Error((await r.text()) || r.statusText);
        apply(await r.json()); toast("Added " + esc(f.name));
      } catch (e) { fail(e); break; }
    }
  }
  // A step by itself: run again whatever its state, or kept as it stands though what it
  // read has changed (it ran before, and is not run at the next Begin).
  const again = names => start("/api/prepare", { only: names });
  const keepAs = names => api("/api/steps/keep", { names }).then(got => { app.S = got; }, fail);
  const keepable = names => names.some(n => where[n] === "stale") && !names.some(n => ["new", "failed"].includes(where[n]));
  const begin = () => (job?.running ? stop() : halted && canContinue("/api/prepare") ? startAgain() : start("/api/prepare", {}));
  let note = $derived(going ? (job.label || "starting") + " " + Math.round(job.fraction * 100) + "%" : halted ? `Stopped${job.label ? " at " + job.label : ""}. What was done is kept.` : job?.error ? job.error.split("\n")[0] : "");
</script>

{#snippet badge(names)}{@const s = stand(names)}<span class="state {s}">{TEXT[s]}</span>
  {#if !job?.running && s !== "off" && clips.length}<span class="acts">
    {#if s === "stale" && keepable(names)}<button class="tx" title="What it made is kept, though what it read has changed. It does not run at the next Begin." onclick={() => keepAs(names)}>Keep</button>{/if}
    <button class="tx" title="Run this step now, by itself" onclick={() => again(names)}>Run</button></span>{/if}{/snippet}
{#snippet bar(names)}{#if names.includes(at)}<div class="bar"><i style:width="{job.fraction * 100}%"></i></div>{/if}{/snippet}
{#snippet step(title, text, names, key, disabled = false)}
  <div class="step"><div><h2 title={text}>{title}{@render badge(names)}</h2></div>
    <button class="switch" role="switch" aria-checked={S[key]} aria-label={title} {disabled} onclick={() => setting({ [key]: !S[key] })}></button>{@render bar(names)}</div>
{/snippet}
{#snippet groq()}
  {#each S.keys as k, i}<span class="key">...{k}<button aria-label="Remove key" onclick={() => keys({ remove: i })}>×</button></span>{/each}
  <input type="password" placeholder="Add a Groq key" size="22" autocomplete="off" bind:value={newkey}><button class="btn small" onclick={() => keys({ add: newkey })}>Add</button>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section id="prepare" hidden={ui.view !== "prepare"} class:over
  ondragover={e => { e.preventDefault(); over = true; }} ondragleave={() => (over = false)}
  ondrop={e => { e.preventDefault(); over = false; if (!job?.running) addClips([...e.dataTransfer.files]); }}>
<div class="steps">
  <div class="phead"><h1 title="What is chosen here is kept for the {S.series} series. Steps that are up to date are skipped.">{P.title || "Project"}</h1><span id="jobline">{note}</span><button class="btn" class:primary={!job?.running} id="begin" disabled={!clips.length} onclick={begin}>{job?.running ? "Stop" : halted ? "Continue" : "Begin"}</button></div>
  {#if !clips.length}<p>{P.stream ? "This stream has no recording." : "Add the recording."}</p>{/if}

  <div class="step" id="audiostep">
    <div><h2>{P.stream || S.picture ? "Recording" : "Audio"}{#if ["ingest", "audio"].includes(at)}<span class="state going">running</span>{:else if clips.length}<span class="state {P.audio_stale ? 'stale' : 'done'}">{P.audio_stale ? "changed, begin takes it in" : clips.length > 1 ? clips.length + " clips" : "added"}</span>{/if}</h2></div>
    {#if !P.stream}
      {#if clips.length}<button class="btn small" onclick={() => picker.click()}>Add a clip</button>
      {:else}<button class="drop" onclick={() => picker.click()}>Drop a recording here, or choose a file</button>{/if}
    {/if}
    {#each clips as c, i}
      <div class="clip"><span class="grow">{c.name}</span><span class="mono">{c.seconds == null ? "new" : clock(c.seconds, 0)}</span>
        {#if !P.stream}<button class="tx" title="Take this clip out" aria-label="Take out {c.name}" onclick={() => change("/api/clips/remove", { index: i })}>×</button>{/if}</div>
    {/each}
    <input type="file" accept="audio/*,.m4a,.flac,.opus,.wav,.mp3,.ogg,.aac" multiple hidden bind:this={picker} onchange={e => addClips([...e.target.files])}>
    {@render bar(["ingest", "audio"])}
  </div>

  {#if S.stream}{@render step("YouTube's copy", "Downloads the stream as YouTube kept it and sets its clock against the recording.", ["vod", "calibrate"], "use_vod")}{/if}
  {@render step("Clean voice", "Separates the voice from noise and music before anything listens.", ["clean"], "clean")}

  <div class="step"><div><h2 title={S.online ? "The audio is sent to Groq." : "Runs on this computer."}>Transcribe{@render badge(["vocab", "transcribe"])}</h2></div>
    <div class="seg"><button aria-pressed={!S.online} onclick={() => online(false)}>This computer</button><button aria-pressed={S.online} onclick={() => online(true)}>Groq</button></div>
    <div class="more">
      <select aria-label="Model" value={S.model} onchange={e => setting({ model: e.target.value })}>{#each S.online ? S.online_models : S.models as m}<option>{m}</option>{/each}</select>
      <input type="text" id="lang" value={S.language} size="4" aria-label="Language code" title="Language code, like hi or en, or auto. Kept for the series." onchange={e => setting({ language: e.target.value })}>
      {#if S.online}{@render groq()}{/if}
    </div>
    {@render bar(["vocab", "transcribe"])}
  </div>

  <div class="step"><div><h2 title={S.text_model ? "Fix terms and Emotion send the transcript's text to Groq." : "Fix terms and Emotion read the transcript on this computer."}>Reading model</h2></div>
    <div class="seg"><button aria-pressed={!S.text_model} onclick={() => setting({ text_model: "" })}>This computer</button><button aria-pressed={!!S.text_model} onclick={() => setting({ text_model: S.text_model || S.text_models[0] })}>Groq</button></div>
    {#if S.text_model}
      <div class="more"><select aria-label="Reading model" value={S.text_model} onchange={e => setting({ text_model: e.target.value })}>{#each S.text_models as m}<option>{m}</option>{/each}</select>{#if !S.online}{@render groq()}{/if}</div>
    {/if}
  </div>

  {@render step("Fix terms", "Replaces misheard words with the project's own terms.", ["correct"], "correct")}
  {@render step("Emotion", "Names the emotion each sentence expresses.", ["emotion"], "emotion")}
  {@render step("Tone of voice", "Hears how each sentence sounds against the speaker's usual.", ["voice"], "voice")}
  {#if S.picture}
    {@render step("Frames", "Saves a frame of the picture at every change of scene, to look through and to find clips by.", ["frames"], "frames")}
    {@render step("Read the screen", "Reads the text on every saved frame, so what was on screen can be searched.", ["ocr"], "ocr", !S.frames)}
  {/if}

  <div class="step"><div><h2 title="What happened when: commits, silences, activity, chapters, a check for secrets, and the index the library searches.">Index{@render badge(ALSO_NAMES)}</h2></div><span></span>
    <div class="also">{#each ALSO as [name, text]}<span class={name === at ? "going" : where[name]}><i></i>{text}</span>{/each}</div>
    {@render bar(ALSO_NAMES)}
  </div>

  <div class="step"><div><h2 title="Splits the speech at every pause and hears each line on its own, so every take shows.">Find lines<span class="state {lines[0]}">{lines[1]}</span></h2></div>
    <button class="btn small" id="redo" disabled={!!job?.running} onclick={() => start("/api/prepare", { redo: true })}>Find again</button>{@render bar(LINES)}</div>

  <div class="step"><div><h2 title={{ keep: "Left as recorded.", short: "Whatever is beyond the longest pause is removed.", fast: "A pause plays as recorded for a moment, then faster." }[pm]}>Pauses</h2></div>
    <div class="seg">{#each [["keep", "As recorded"], ["short", "Shorten"], ["fast", "Speed up"]] as [v, t]}<button aria-pressed={pm === v} onclick={() => pauses(v)}>{t}</button>{/each}</div>
    {#if pm !== "keep"}
      <div class="more"><label class="num">{pm === "fast" ? "Speed up after" : "Longest pause"} <input type="number" min="0" max="5" step="0.1" bind:value={pmax} onchange={() => pauses()}> s</label>
        {#if pm === "fast"}<label class="num">Speed <input type="number" min="1.5" max="16" step="0.5" bind:value={pspeed} onchange={() => pauses()}> x</label>{/if}</div>
    {/if}
  </div>
  <div class="step"><div><h2 title="Brings the exported file to one steady level, -16 LUFS.">Even loudness</h2></div><button class="switch" role="switch" aria-checked={S.loudness != null} aria-label="Even loudness" onclick={loudness}></button></div>
  <div class="step"><div><h2 title="After the steps, the model chosen in the chat reads every line and cuts retakes and false starts. Every cut can be undone.">First edit{#if !canAsk()}<span class="state off">no model</span>{/if}</h2></div>
    <button class="switch" role="switch" aria-checked={S.first_edit && canAsk()} aria-label="First edit" disabled={!canAsk()} onclick={() => setting({ first_edit: !S.first_edit })}></button></div>
</div>
</section>
