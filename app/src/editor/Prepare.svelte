<script>
  // Prepare: what is done to the recordings before they can be edited. Each step says where it
  // stands, and how far it is while it runs.
  import { onMount } from "svelte";
  import { app, ui, nr, C, tab, clock, api, fail, apply, change, start, stop, show, setting, canContinue, startAgain, canAsk, doing } from "./core.svelte.js";
  import { fit, loudest } from "./wave.js";
  import { menu } from "../ui/Menu.svelte";
  import { LANGUAGES, seriesOf, tint } from "../lib/projects.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import Choose from "../ui/Choose.svelte";
  import Switch from "../ui/Switch.svelte";

  let P = $derived(app.P), S = $derived(app.S), job = $derived(app.job), clips = $derived(P.clips || []);
  let going = $derived(!!job?.running && job.kind === "prepare"), at = $derived(going ? job.label : null);
  let halted = $derived(!job?.running && !!job?.stopped && job.kind === "prepare");
  let where = $derived(Object.fromEntries(S.steps.map(x => [x.name, x.state])));

  /* ---- the steps ---- */
  const FOUND = ["git", "silence", "activity", "segments", "secrets", "index", "library"], LINES = ["pauses", "chunks"];
  function stand(names) { // of a row: of the engine's steps it stands for
    if (names.includes(at)) return "now";
    if (names === LINES) return !S.lines || S.lines.stale ? "next" : "done";
    const got = names.map(n => where[n]);
    if (got.every(x => x === "off")) return "off";
    if (got.includes("failed")) return "failed";
    return got.every(x => x === "done" || x === "off") ? "done" : "next";
  }
  const model = m => m.replace(/^.*\//, "").replaceAll("-", " ");
  let reads = $derived(S.text_model ? `Groq, ${model(S.text_model)}` : "On this computer");
  let rows = $derived([
    S.stream && { name: "Get YouTube's copy", text: "Sets its clock against the recording", names: ["vod", "calibrate"], key: "use_vod" },
    { name: "Clean the voice", text: "Takes away hum and echo", names: ["clean"], key: "clean" },
    { name: "Write the words", names: ["vocab", "transcribe"], value: `${S.online}:${S.model}`,
      options: [...S.online_models.map(m => [`true:${m}`, `Groq, ${model(m)}`]), ...S.models.map(m => [`false:${m}`, `This computer, ${model(m)}`])],
      pick: v => { const i = v.indexOf(":"); setting({ online: v.slice(0, i) === "true", model: v.slice(i + 1) }); } },
    { name: "Fix names and terms", text: "Uses your series' word list", names: ["correct"], key: "correct", reads: true },
    { name: "Read the feeling", text: "Marks calm, sad or excited lines", names: ["emotion"], key: "emotion", reads: true },
    { name: "Hear the tone of voice", text: "How each line sounds beside your usual", names: ["voice"], key: "voice" },
    S.picture && { name: "Save frames", text: "One at every change of scene", names: ["frames"], key: "frames" },
    S.picture && { name: "Read the screen", text: "What was on it can be searched", names: ["ocr"], key: "ocr", off: !S.frames },
    { name: "Find the lines", text: S.lines ? `${S.lines.count} lines, and what was said twice` : "Every take, and what was said twice", names: LINES },
    { name: "Make it searchable", text: "Chapters, silences, commits and secrets", names: FOUND },
  ].filter(Boolean));
  const SAY = { now: "Now", next: "Next", done: "Done", failed: "Failed", off: "" };
  function more(e, r, s) {
    const run = r.names === LINES ? () => start("api/prepare", { redo: true }) : () => start("api/prepare", { only: r.names });
    const keep = s === "next" && r.names !== LINES && r.names.some(n => where[n] === "stale") && !r.names.some(n => ["new", "failed"].includes(where[n]));
    menu(e, [[s === "done" ? "Do it again" : "Do only this now", run],
      ...(keep ? [["Leave it as it is", () => api("api/steps/keep", { names: r.names }).then(got => (app.S = got), fail)]] : [])], { under: e.currentTarget });
  }

  /* ---- how long is left, from how fast this step has gone ---- */
  let left = $state(""), step = "", since = 0;
  $effect(() => {
    const f = job?.fraction ?? 0; if (at !== step) { step = at; since = Date.now(); left = ""; }
    const s = (Date.now() - since) / 1000; if (!at || s < 5 || f < 0.03) return;
    const more = ((1 - f) * s) / f, m = Math.round(more / 60); left = more < 50 ? "Less than a minute left" : `About ${m > 1 ? m + " minutes" : "a minute"} left`;
  });

  /* ---- the recordings ---- */
  let over = $state(false), picker, adding = $state(false);
  async function add(files) { // where they are: nothing is copied
    if (job?.running || P.stream) return;
    adding = true;
    try { apply(await api("api/clips/here", { paths: await tab.paths(files) })); app.S = await api("api/settings"); } catch (e) { fail(e); } finally { adding = false; picker.value = ""; }
  }
  const VIDEO = /\.(mp4|mkv|mov|webm|avi|ts|flv)$/i;
  const wave = (cv, get) => { $effect(() => {
    ui.rev; if (ui.view !== "prepare") return; const [a, len] = get(); if (!nr.peaks || !len || a * 100 >= nr.peaks.length) return;
    const g = fit(cv), d = devicePixelRatio || 1, n = Math.floor(cv.width / (6 * d)); g.fillStyle = C.dim;
    for (let i = 0; i < n; i++) { const h = Math.max(3 * d, loudest(nr.peaks, a + (i / n) * len, a + ((i + 1) / n) * len) * cv.height); g.beginPath(); g.roundRect(i * 6 * d, (cv.height - h) / 2, 3 * d, h, 1.5 * d); g.fill(); }
  }); };
  const before = i => clips.slice(0, i).reduce((s, c) => s + (c.seconds || 0), 0);

  /* ---- the series, and where the work is done ---- */
  let all = $state.raw(new Map()), slug = $state("");
  const mine = $derived(all.get(slug));
  onMount(async () => {
    const H = await api("/api/projects").catch(() => null); if (!H) return;
    all = seriesOf(H); slug = H.projects.find(p => p.name === P.name)?.series ?? "";
  });
  const change_series = e => menu(e, [...all.values()].filter(s => s.slug !== "rehearse").map(s => [s.name, () => s.slug !== slug && tab.move(s.slug), { on: s.slug === slug }]), { under: e.currentTarget });
  let langs = $derived(LANGUAGES.some(l => l[0] === S.language) ? LANGUAGES : [...LANGUAGES, [S.language, S.language]]);
  const online = on => setting({ online: on, text_model: on ? S.text_model || S.text_models[0] : "", ...(on && !S.online_models.includes(S.model) ? { model: S.online_models[0] } : {}) });
  let key = $state(""), asking = $state(false);
  const keys = body => api("api/keys", body).then(s => { app.S = s; key = ""; asking = false; }, fail);
  const key_menu = e => menu(e, [["Add another", () => (asking = true)], null, ...S.keys.map((k, i) => [`Remove the one ending in ${k}`, () => keys({ remove: i }), { bad: true }])], { under: e.currentTarget });

  const begin = () => (job?.running ? stop() : halted && canContinue("api/prepare") ? startAgain() : start("api/prepare", {}));
  let failed = $derived(!job?.running && job?.kind === "prepare" && job.error ? job.error.split("\n")[0] : ""), tools = $derived(/aftercast setup/.test(failed));
  let ready = $derived(!going && P.ready && rows.every(r => ["done", "off"].includes(stand(r.names))));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<section id="prepare" hidden={ui.view !== "prepare"} ondragover={e => { e.preventDefault(); over = true; }} ondragleave={e => { if (!e.currentTarget.contains(e.relatedTarget)) over = false; }} ondrop={e => { e.preventDefault(); over = false; add(e.dataTransfer.files); }}>
  <header>
    <div><h1>{going ? "Getting it ready" : failed ? "It could not finish" : ready ? "Ready to edit" : halted ? "Stopped" : "Get it ready to edit"}</h1>
      <p title={failed}>{(tools ? "The tools that listen are not on this computer yet." : failed.replace(/^stage \w+ failed: /, "")) || (going ? "You can leave this tab. It tells you when it is ready." : halted ? "What was done is kept." : ready ? "Everything here is up to date." : P.stream && !clips.length ? "This stream has no recording." : "Drop in the sound or video. Aftercast listens, writes the words and finds what to cut.")}</p></div>
    {#if job?.running}<button class="btn big raised" onclick={begin}>Stop</button>
    {:else if tools}<div class="two"><button class="btn big raised" onclick={begin}>Try again</button><button class="btn big next bare" onclick={() => tab.go("welcome")}>Get the tools</button></div>
    {:else if ready}<button class="btn big next bare" onclick={() => show("edit")}>Edit it</button>
    {:else}<button class="btn big next bare" id="begin" disabled={!clips.length} onclick={begin}>{halted ? "Continue" : failed ? "Try again" : "Begin"}</button>{/if}
  </header>
  <div class="cols">
    <div>
      <h2>Recordings</h2>
      {#each clips as c, i}
        <div class="rec"><Icon name={VIDEO.test(c.name) ? "film" : "mic"} /><span><b title={c.name}>{c.name}</b>{#if c.gone && P.lost}<button class="lost" onclick={() => (ui.without = false)}>Not where it was. Find it</button>{:else}<small>{c.seconds == null ? "New" : clock(c.seconds, 0)}</small>{/if}</span>
          <canvas use:wave={() => [before(i), c.seconds]}></canvas>
          {#if !P.stream && !job?.running}<button class="tool" title="Take it out. The file itself stays." aria-label="Take out {c.name}" onclick={() => change("api/clips/remove", { index: i })}><Icon name="trash" size={18} /></button>{/if}</div>
      {/each}
      {#if !P.stream}
        <div class="drop" class:over class:tall={!clips.length}><button disabled={!!job?.running || adding} onclick={() => picker.click()}><Icon name="plus" />{adding ? "Adding it" : clips.length ? "Drop another here" : "Drop the sound or video here"}</button><button onclick={() => tab.go("record")}>or record one now</button></div>
        <input type="file" accept="audio/*,video/*,.m4a,.flac,.opus,.mkv,.ogg,.aac" multiple hidden bind:this={picker} onchange={e => add(e.target.files)}>
      {/if}

      <h2>Series</h2>
      <div class="series" style={tint(mine?.colour)}><Ring size={230} /><div><b>{S.series}</b><small>Its language, captions and music are used here too</small></div>
        {#if !P.stream && all.size > 1 && !job?.running}<button class="btn" onclick={change_series}><Icon name="down" size={16} />Change series</button>{/if}</div>
      <div class="opt"><span>Language</span><div class="chips">{#each langs as [code, l]}<button aria-pressed={S.language === code} disabled={going} onclick={() => setting({ language: code })}>{l}</button>{/each}</div></div>
      <div class="opt"><span>Work done</span><div class="chips"><button aria-pressed={S.online} disabled={going} title="The sound and the words are sent to Groq" onclick={() => online(true)}>Online, faster</button><button aria-pressed={!S.online} disabled={going} title="Nothing leaves this computer" onclick={() => online(false)}>On this computer</button></div></div>
      {#if S.online || S.text_model}
        <div class="opt"><span>Groq</span>{#if asking || !S.keys.length}<form onsubmit={e => { e.preventDefault(); if (key.trim()) keys({ add: key }); }}><input class="txt" type="password" placeholder="Paste a key from console.groq.com" aria-label="A Groq key" autocomplete="off" bind:value={key}><button class="btn small raised" disabled={!key.trim()}>Keep it</button></form>
          {:else}<button class="count" aria-haspopup="menu" onclick={key_menu}>{S.keys.length} {S.keys.length > 1 ? "keys" : "key"}<Icon name="down" size={16} /></button>{/if}</div>
      {/if}
    </div>

    <div class="does">
      {#if going}<div class="far"><h2>{doing(job)}</h2><b>{Math.round(job.fraction * 100)}%</b></div><div class="bar"><i style:width="{job.fraction * 100}%"></i></div><p>{left || "Working"}</p>
      {:else}<h2>What it does</h2>{/if}
      {#each going ? rows.filter(r => stand(r.names) !== "off") : rows as r (r.name)}{@const s = stand(r.names)}
        <div class="row s-{s}" class:going>
          {#if going}<i class="mark">{#if s === "done"}<Icon name="check" size={18} />{:else if s === "now"}<Icon name="loop" size={18} />{/if}</i>{/if}
          <div class="grow"><b>{r.name}</b>
            {#if r.options && !going}<Choose label={r.name} value={r.value} options={r.options} pick={r.pick} />
            {:else if r.reads && !going && s !== "off"}<Choose label="{r.name}, read by" value={S.text_model} options={[["", "On this computer"], ...S.text_models.map(m => [m, `Groq, ${model(m)}`])]} pick={m => setting({ text_model: m })} />
            {:else}<small>{r.options ? r.options.find(o => o[0] === r.value)?.[1] : r.text}</small>{/if}</div>
          {#if going}<span class="say">{s === "next" ? "After" : SAY[s]}</span>
          {:else if s !== "off" && clips.length && !job?.running}<button class="say" title="Do it by itself" aria-haspopup="menu" onclick={e => more(e, r, s)}>{SAY[s]}</button>{/if}
          {#if r.key && !going}<Switch hidden label={r.name} on={S[r.key]} disabled={r.off} set={v => setting({ [r.key]: v })} />{:else if !going}<i class="gap"></i>{/if}
        </div>
      {/each}
      {#if !going}<div class="row" class:s-off={!S.first_edit}><div class="grow"><b>A first edit by Claude</b><small>{canAsk() ? "Cuts false starts after. You can undo all of it" : "Claude Code is not set up on this computer"}</small></div><Switch hidden label="A first edit by Claude" on={S.first_edit && canAsk()} disabled={!canAsk()} set={v => setting({ first_edit: v })} /></div>{/if}
    </div>
  </div>
</section>

<style>
  section { height: 100%; overflow-y: auto; padding: 88px 60px 40px; } section[hidden] { display: none; }
  header { display: flex; justify-content: space-between; align-items: center; gap: 24px; max-width: 1480px; margin: 0 auto 28px; } h1 { font: 800 44px/1.15 var(--head); margin: 0; } header p { margin: 6px 2px 0; font-size: 17px; color: var(--dim); } .two { display: flex; gap: 10px; }
  .cols { display: grid; grid-template-columns: minmax(0, 700fr) minmax(0, 740fr); gap: 40px; max-width: 1480px; margin: 0 auto; align-items: start; } h2 { font: 700 22px var(--head); margin: 0 2px 12px; }
  .rec { display: flex; align-items: center; gap: 16px; height: 76px; padding: 0 16px 0 20px; border-radius: 20px; background: var(--panel); margin-bottom: 10px; } .rec > :global(svg) { color: var(--dim); } .rec span { flex: 1; min-width: 0; } .rec b { display: block; font-weight: 600; font-size: 17px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .rec canvas { width: 46%; height: 44px; } small { color: var(--dim); font-size: 14.5px; }
  .drop { display: flex; align-items: center; justify-content: center; gap: 0; height: 86px; border: 1.5px dashed var(--faint); border-radius: 20px; margin-bottom: 26px; font-size: 16.5px; } .drop.tall { height: 170px; } .drop.over { background: var(--raised); border-color: var(--marigold); } .drop button { display: flex; align-items: center; gap: 12px; height: 44px; padding: 0 6px; color: var(--dim); font-weight: 500; } .drop button:hover { color: var(--text); } .drop :global(svg) { color: var(--marigold-text); }
  .series { position: relative; overflow: hidden; display: flex; align-items: center; justify-content: space-between; min-height: 112px; padding: 0 20px 0 24px; border-radius: 26px; background: var(--c); color: var(--on); margin-bottom: 14px; } .series :global(> svg) { position: absolute; right: 60px; top: -50px; color: var(--ring); } .series div { position: relative; } .series b { display: block; font: 800 34px/1.2 var(--head); } .series small { color: inherit; } .series .btn { position: relative; background: var(--on); color: var(--c); height: 40px; font-size: 15.5px; }
  .opt { display: flex; align-items: center; justify-content: space-between; min-height: 52px; padding: 0 2px; font-weight: 500; font-size: 16px; } .opt form { display: flex; gap: 8px; width: 70%; } .count { display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 12px; border-radius: 11px; font-weight: 600; } .count:hover { background: var(--raised); }
  .does { border-radius: 26px; background: var(--panel); padding: 22px 26px 10px; } .does h2 { margin-left: 0; }
  .row { display: flex; align-items: center; gap: 14px; min-height: 66px; border-top: 1px solid var(--line); } h2 + .row { border: 0; } .row.going { min-height: 56px; } .row b { display: block; font-weight: 600; font-size: 16.5px; } .row.s-off b, .row.going.s-next b { color: var(--dim); } .row :global(.choose) { height: 24px; min-height: 0; padding: 0 6px; margin-left: -6px; font-weight: 400; font-size: 14.5px; color: var(--dim); }
  .say { font-weight: 500; font-size: 15px; padding: 0 10px; } button.say { height: 32px; border-radius: 10px; } button.say:hover { background: var(--raised); } .s-done .say { color: var(--moss-text); } .s-next .say, .s-now .say { color: var(--marigold-text); } .going.s-next .say { color: var(--dim); } .s-failed .say { color: var(--red); font-weight: 600; } .gap { width: 38px; }
  .mark { width: 22px; display: grid; place-items: center; } .mark:empty::after { content: ""; width: 8px; height: 8px; border-radius: 50%; background: var(--faint); } .s-done .mark { color: var(--moss-text); } .s-now .mark { color: var(--marigold-text); }
  .far { display: flex; justify-content: space-between; } .far b { font: 800 26px var(--head); color: var(--marigold-text); } .bar { height: 8px; border-radius: 4px; background: var(--hover); overflow: hidden; } .bar i { display: block; height: 100%; border-radius: 4px; background: var(--marigold); transition: width .4s; } .does > p { color: var(--dim); margin: 10px 0 12px; }
  @media (max-width: 1100px) { .cols { grid-template-columns: 1fr; } section { padding: 80px 28px 30px; } }
  .lost { min-height: 0; display: block; font-size: 14px; color: var(--marigold-text); } .lost:hover { text-decoration: underline; }
</style>
