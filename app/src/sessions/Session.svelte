<script>
  import { api, project } from "../lib/api.js";
  import { kind } from "../lib/look.js";
  import { seriesOf, size, tint, title as called } from "../lib/projects.js";
  import { cap, clock, day } from "../lib/time.js";
  import { shell, go, name as nameTab, fail, say } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";

  let { id, on, place } = $props();
  let name = $derived(read(place).rest[0]);
  let H = $state.raw(null), S = $state.raw(null), P = $state.raw(null), only = $state(null), look = $state(null), gone = $state(false);
  $effect(() => {
    shell.changes; const at = project(name);
    if (!on) return;
    api("/api/projects").then(g => (H = g), fail);
    api(at + "/api/session").then(g => { S = g; gone = false; }, () => (gone = true));
    api(at + "/api/publish").then(g => (P = g), () => (P = null));
  });
  let series = $derived(seriesOf(H)), p = $derived(H?.projects.find(p => p.name === name)), of = $derived(series.get(p?.series));
  $effect(() => { if (p) nameTab(id, called(p, series)); });

  const GROUPS = [["Said", "Words"], ["Chat", "Chat"], ["Question", "Questions"], ["Your note", "Notes"], ["Typed", "Typed"], ["On screen", "Screen"]];
  let groups = $derived(GROUPS.map(([k, l]) => [k, l, S?.happened.filter(h => kind(h.kind)[0] === k).length ?? 0]).filter(g => g[2]));
  let of1 = $derived(only ?? groups[0]?.[0]);
  // ponytail: the first 600 of a kind; draw only the rows in sight if long streams need all
  let rows = $derived((S?.happened ?? []).filter(h => look ? h.text.toLowerCase().includes(look.toLowerCase()) : kind(h.kind)[0] === of1));
  let facts = $derived(S && [cap(day(S.created)), S.seconds && clock(S.seconds) + " recorded", S.live && clock(S.live) + " live"].filter(Boolean).join(", "));
  const step = s => ({ done: ["Done", "done"], stale: ["Needs doing again", "next"], failed: ["Failed", "red"], new: ["Not yet", "dim"], off: ["Off", "dim"] })[s] ?? ["Not yet", "dim"];
  let after = $derived(S && [
    ["Words written", ...step(S.steps.transcribe)],
    ...(S.steps.frames !== "off" ? [["Pictures of the screen", ...(S.frames ? [S.frames.toLocaleString("en")] : step(S.steps.frames))]] : []),
    ...(S.steps.ocr !== "off" ? [["Text on the screen read", ...step(S.steps.ocr)]] : []),
    ...(S.stream ? [["Commits found", String(S.happened.filter(h => h.kind === "commit").length)]] : []),
    ["Shorts found", String(S.found)],
    ["Secrets on the screen", ...(S.secrets === null ? ["Not looked yet", "dim"] : S.secrets ? [String(S.secrets), "red"] : ["None seen", "done"])],
  ]);
  let chapters = $derived(P?.chapters ?? []);
  const at = t => go(`editor/${name}?t=${t.toFixed(2)}`);
  const chapterText = () => chapters.map(c => `${c.ts} ${c.title}`).join("\n");
</script>

{#if gone}<p class="gone">This session is not here any more.</p>{/if}
{#if S && p && !gone}
<div class="all">
  <header style={tint(of?.colour)}>
    <Ring size={420} />
    <div><p>{of?.name} #{p.episode}</p><h1 title={called(p, series)}>{called(p, series)}</h1><span>{facts}</span></div>
    <button class="btn next" onclick={() => go("editor/" + name)}><Icon name="film" />{p.clips && !p.cover && !p.stream ? "Edit this recording" : "Edit this video"}</button>
  </header>

  <section class="panel happened">
    <div class="top"><h2>What happened</h2><button class="tool" aria-label="Look in this session" aria-pressed={look !== null} onclick={() => (look = look === null ? "" : null)}><Icon name={look === null ? "search" : "close"} /></button></div>
    <!-- svelte-ignore a11y_autofocus -->
    {#if look !== null}<input class="field" autofocus bind:value={look} placeholder="Look in this session" onkeydown={e => e.key === "Escape" && (look = null)}>
    {:else}<div class="chips">{#each groups as [k, label, n]}<button aria-pressed={k === of1} onclick={() => (only = k)}>{label}{#if k !== "Said"}<small>{n}</small>{/if}</button>{/each}</div>{/if}
    <div class="rows">
      {#each rows.slice(0, 600) as h}
        <button onclick={() => at(h.at)}><time>{clock(h.at)}</time><span>{#if h.who}<b>{h.who}</b>{" "}{/if}{h.text}</span><Icon name="play" size={16} /></button>
      {:else}<p class="dim">{look ? "Not in this session" : "Nothing yet. What was said is here once the project is prepared."}</p>{/each}
    </div>
  </section>

  <div class="mid">
    <section class="panel">
      <div class="top"><h2>Chapters</h2>{#if chapters.length}<button class="btn small" onclick={() => navigator.clipboard.writeText(chapterText()).then(() => say("Copied"), fail)}><Icon name="copy" size={17} />Copy</button>{/if}</div>
      <div class="lines">{#each chapters as c}<div><span title={c.title}>{c.title}</span><b>{clock(c.vod_t)}</b></div>{:else}<p class="dim">No chapters</p>{/each}</div>
    </section>
    <section class="panel">
      <div class="top"><h2>Description</h2><button class="btn small" onclick={() => go(`editor/${name}/description`)}><Icon name="out" size={17} />Open</button></div>
      <div class="text">{P?.description ?? ""}{#if !P?.description}<p class="dim">Nothing written yet</p>{/if}</div>
      {#if P?.description}<small class="dim">{P.chars.toLocaleString("en")} of 5,000{P.pushed ? ", as sent to YouTube" : S.stream ? ", not sent yet" : ""}</small>{/if}
    </section>
  </div>

  <section class="panel after">
    <h2>{S.stream ? "After the stream" : "Prepared"}</h2>
    <div class="lines">{#each after as [what, state, how]}<div><span>{what}</span><b class={how}>{state}</b></div>{/each}</div>
    <div class="dos">
      <button onclick={() => go(`editor/${name}/shorts`)}><Icon name="phone" size={20} /><span><b>Shorts</b><small>{S.found} found, {S.shorts} exported</small></span><Icon name="right" /></button>
      <button onclick={() => go(`editor/${name}/prepare`)}><Icon name="loop" size={20} /><span><b>{p.lines || p.prepared ? "Do the steps again" : "Prepare it"}</b><small>Words, pictures and what is in them</small></span><Icon name="right" /></button>
      <button onclick={() => api("/api/projects/show", { name }).catch(fail)}><Icon name="folder" size={20} /><span><b>Show the files</b><small>{size(S.bytes)}</small></span><Icon name="right" /></button>
      <button class="bad" onclick={() => (shell.over = { kind: "delete", p, name: called(p, series), colour: of?.colour })}><Icon name="trash" size={20} /><span><b>Delete this session</b><small>Everything kept of it goes too</small></span><Icon name="right" /></button>
    </div>
  </section>
</div>
{/if}

<style>
  .gone { padding: 60px; text-align: center; color: var(--dim); font-size: 17px; }
  .all { height: 100%; min-height: 720px; padding: 12px 16px 16px; display: grid; grid-template: 144px minmax(0, 1fr) / 35.7fr 30.6fr 31.6fr; gap: 16px; }
  header { grid-column: 1 / 4; position: relative; overflow: hidden; border-radius: 28px; background: var(--c); color: var(--on); display: flex; align-items: center; justify-content: space-between; padding: 0 28px 0 30px; }
  header > :global(svg) { position: absolute; left: 56%; top: -90px; color: var(--ring); } header > * { position: relative; } header div { min-width: 0; }
  header p { font-weight: 600; font-size: 17px; } h1 { font-size: 50px; font-weight: 800; margin: 0 0 4px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding-bottom: 4px; } header span { font-weight: 500; font-size: 16px; }
  header .btn { height: 54px; font-size: 18px; padding: 0 22px 0 19px; border-radius: 17px; flex: none; }
  h2 { font-size: 22px; } .top { display: flex; justify-content: space-between; align-items: center; height: 38px; }
  .panel { padding: 12px 20px 18px; min-height: 0; min-width: 0; display: flex; flex-direction: column; }
  .btn.small { height: 36px; padding: 0 8px 0 6px; font-size: 15px; border-radius: 11px; margin-right: -4px; }
  .happened { padding: 12px 8px 8px; } .happened .top { padding: 0 6px 0 12px; } .happened .chips { padding: 6px 4px 14px; gap: 0; } .happened .chips button { height: 34px; padding: 0 12px; font-size: 14px; } .field { height: 40px; margin: 6px 4px 14px; width: auto; font-size: 16px; font-weight: 500; border-radius: 13px; }
  .rows { overflow: auto; flex: 1; user-select: text; } .rows > p { padding: 12px; }
  .rows button { width: 100%; display: grid; grid-template-columns: 54px 1fr 18px; gap: 16px; align-items: baseline; text-align: left; padding: 12px 14px 12px 0; border-radius: 13px; font-size: 16px; line-height: 21px; color: var(--dim); }
  .rows button:hover { background: var(--raised); color: var(--text); } .rows time { text-align: right; font-size: 15px; } .rows button > :global(svg) { visibility: hidden; align-self: center; } .rows button:hover > :global(svg) { visibility: visible; } .rows b { color: var(--text); font-weight: 600; }
  .mid { display: grid; grid-template-rows: 1fr 1fr; gap: 16px; min-height: 0; }
  .lines { overflow: auto; } .lines div { display: flex; justify-content: space-between; gap: 16px; height: 44px; align-items: center; font-size: 16px; } .lines span { color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .lines b { font-weight: 600; flex: none; }
  .after .lines { flex: none; margin: 6px 0 12px; } .after .lines div { height: 36px; } .after { overflow: auto; } .after h2 { margin-top: 6px; }
  .text { flex: 1; overflow: auto; white-space: pre-wrap; color: var(--dim); font-size: 15px; line-height: 23px; margin: 6px 0; user-select: text; overflow-wrap: anywhere; } .panel > small { font-size: 13px; }
  .dos { display: grid; gap: 6px; margin: 0 -8px; } .dos button { height: 58px; border-radius: 17px; background: var(--raised); display: flex; align-items: center; gap: 16px; padding: 0 18px; text-align: left; } .dos button:hover { background: var(--hover); } .dos span { flex: 1; } .dos b { display: block; font-weight: 600; font-size: 16px; } .dos small { font-size: 13px; color: var(--dim); } .dos .bad > :global(svg:first-child), .dos .bad b { color: var(--red); }
</style>
