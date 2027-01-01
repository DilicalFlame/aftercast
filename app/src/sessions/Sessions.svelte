<script>
  import { api, project } from "../lib/api.js";
  import { kind, parts } from "../lib/look.js";
  import { length, seriesOf, stands, tint, title as called } from "../lib/projects.js";
  import { clock, short } from "../lib/time.js";
  import { shell, go, fail, changed } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import { projectMenu } from "../home/project.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Rename from "../ui/Rename.svelte";
  import Ring from "../ui/Ring.svelte";

  let { on, place } = $props();
  let H = $state.raw(null), pick = $state(null), order = $state("new"), how = $state(""), naming = $state(null);
  let q = $state(""), since = $state(""), meaning = $state(false), got = $state.raw(null), only = $state(null), at = $state(0), near = $state.raw(null), field = $state(), busy = $state(false);
  $effect(() => { shell.changes; if (on) api("/api/projects").then(g => (H = g), fail); });
  $effect(() => { const w = read(place).q; q = w.q ?? ""; pick = w.series ?? null; });

  let series = $derived(seriesOf(H)), byName = $derived(new Map(H?.projects.map(p => [p.name, p])));
  let shown = $derived((H?.projects ?? []).filter(p => pick ? p.series === pick : !p.rehearsal));
  let list = $derived.by(() => {
    const l = shown.filter(p => !how || (how === "done" ? stands(p).far === 3 : how === "bad" ? p.failed : stands(p).far < 3));
    return order === "new" ? l : l.toSorted(order === "old" ? (a, b) => a.created.localeCompare(b.created) : order === "long" ? (a, b) => (b.seconds ?? 0) - (a.seconds ?? 0) : (a, b) => b.touched - a.touched);
  });
  let kinds = $derived([[null, "Everything", (H?.projects ?? []).filter(p => !p.rehearsal).length], ...[...series.values()].map(s => [s.slug, s.name, H.projects.filter(p => p.series === s.slug).length]).filter(k => k[2])]);

  // Looks while typing; only the last answer counts.
  let n = 0, timer;
  $effect(() => {
    const ask = q.trim(), from = since, of = pick, mean = meaning, me = ++n;
    clearTimeout(timer);
    if (ask.length < 2) { got = null; busy = false; return; }
    busy = true;
    timer = setTimeout(() => api("/api/find?" + new URLSearchParams({ q: ask, since: from, series: of ?? "", meaning: mean }))
      .then(g => { if (me === n) { got = g; at = 0; only = null; busy = false; } }, e => { if (me === n) { busy = false; fail(e); } }), 220);
  });
  const GROUPS = [[null, "Everywhere"], ["Said"], ["Chat"], ["Question", "Questions"], ["Typed"], ["On screen"], ["Your note", "Notes"], ["Chapter", "Chapters"], ["Commit", "Commits"]];
  let groups = $derived(GROUPS.map(([k, l]) => [k, l ?? k, k ? got?.hits.filter(h => kind(h.kind)[0] === k).length : got?.hits.length]).filter(g => g[2]));
  let hits = $derived(got?.hits.filter(h => !only || kind(h.kind)[0] === only) ?? []);
  let hit = $derived(hits[at]);
  $effect(() => { const h = hit; near = null; if (h) api(`${project(h.name)}/api/around?t=${h.at}`).then(g => { if (h === hit) near = g.lines; }, () => {}); });
  const where = p => `${called(p, series)}, ${short(p.created)}`;
  const openHit = h => go(`editor/${h.name}?t=${h.at.toFixed(2)}`);

  function keys(e) {
    if (e.key === "Escape") { if (q) q = ""; else field.blur(); }
    else if (got && e.key === "ArrowDown") at = Math.min(at + 1, hits.length - 1);
    else if (got && e.key === "ArrowUp") at = Math.max(at - 1, 0);
    else if (got && e.key === "Enter" && hit) openHit(hit);
    else return;
    e.preventDefault();
    document.querySelector(".hit.on")?.scrollIntoView({ block: "nearest" });
  }
  const begin = e => menu(e, [["New project", () => go("new"), { icon: "plus" }], ["New series", () => (shell.over = { kind: "series" }), { icon: "folderplus" }], null, ["Newest first", () => (order = "new"), { icon: "down", on: order === "new" }], ["Oldest first", () => (order = "old"), { icon: "up", on: order === "old" }], ["Longest first", () => (order = "long"), { icon: "clock", on: order === "long" }], ["Last opened first", () => (order = "touched"), { icon: "note", on: order === "touched" }]]);
  async function rename(p, title) { naming = null; if (title) await api("/api/projects/rename", { name: p.name, title }).then(changed, fail); }
</script>

{#if H}
<div class="all" class:found={got} role="presentation" oncontextmenu={begin}>
  <div class="head">
    <h1>Past sessions</h1>
    <label class="find"><Icon name="search" size={got ? 22 : 18} />
      <input bind:this={field} bind:value={q} onkeydown={keys} placeholder="Anything said, typed, chatted or shown" aria-label="Search every session" spellcheck="false">
      {#if got}<span>{got.hits.length ? `${got.hits.length} found in ${new Set(got.hits.map(h => h.name)).size} ${new Set(got.hits.map(h => h.name)).size === 1 ? "session" : "sessions"}` : busy ? "" : "Nothing found"}</span>{/if}
      {#if q}<button class="tool" aria-label="Clear" onclick={() => (q = "")}><Icon name="close" /></button>{/if}</label>
  </div>

  <div class="bar">
    <div class="chips" role="group">
      {#if got}{#each groups as [k, label, count]}<button aria-pressed={only === k} onclick={() => { only = k; at = 0; }}>{label}<small>{count}</small></button>{/each}
      {:else}{#each kinds as [slug, label, count]}<button aria-pressed={pick === slug} onclick={() => (pick = slug)}>{label}<small>{count}</small></button>{/each}{/if}
    </div>
    <div class="right">
      {#if got}
        <Choose label="Series" value={pick ?? ""} options={[["", "Any series"], ...kinds.slice(1)]} pick={v => (pick = v || null)} />
        <Choose label="Time" value={since} options={[["", "Any time"], ["7d", "This week"], ["30d", "This month"], ["365d", "This year"]]} pick={v => (since = v)} />
        <label class="switch" title="Finds the same thought in other words. Slower."><span>Also by meaning</span><input type="checkbox" role="switch" bind:checked={meaning}></label>
      {:else}
        <Choose label="Order" value={order} options={[["new", "Newest first"], ["old", "Oldest first"], ["touched", "Last worked on"], ["long", "Longest first"]]} pick={v => (order = v)} />
        <Choose label="State" value={how} options={[["", "Any state"], ["open", "Not finished"], ["done", "Exported"], ["bad", "A step failed"]]} pick={v => (how = v)} />
      {/if}
    </div>
  </div>

  {#if got}
    <div class="split">
      <div class="hits" class:busy>
        {#each hits as h, i}
          {@const p = byName.get(h.name)}
          <button class="hit" class:on={i === at} onclick={() => (at = i)} ondblclick={() => openHit(h)}>
            <Icon name={kind(h.kind)[1]} size={20} />
            <span><strong>{h.who ? h.who + ": " : ""}{#each parts(h.text, q) as [t, m]}{#if m}<mark>{t}</mark>{:else}{t}{/if}{/each}</strong>
              <small>{kind(h.kind)[0]} in {p ? where(p) : h.name}, {clock(h.at)}</small></span>
          </button>
        {/each}
        {#if meaning && got.notes.length}<p class="note">Searching by meaning is off until the listening tools are installed.</p>{/if}
      </div>
      {#if hit}
        {@const p = byName.get(hit.name)}
        <aside class="panel">
          <div class="pic" style={tint(series.get(p?.series)?.colour)}>
            <Ring size={300} />
            {#key hit}<img src="{project(hit.name)}/media/frame?t={hit.at}" alt="" onerror={e => e.target.remove()}>{/key}
          </div>
          {#if p}<h2>{called(p, series)}</h2><small>{series.get(p.series)?.name} #{p.episode}, at {clock(hit.at)}</small>{/if}
          <div class="near">{#if hit.kind !== "spoken" || !near?.length}<p class="here">{hit.who ? hit.who + ": " : ""}{hit.text}</p>{/if}
            {#each near ?? [] as l}<p class:here={l.here && hit.kind === "spoken"}>{l.text}</p>{/each}</div>
          <div class="do"><button class="btn next" onclick={() => openHit(hit)}><Icon name="play" />Open it here</button><button class="btn raised" onclick={() => go(`editor/${hit.name}/shorts?t=${hit.at.toFixed(2)}`)}><Icon name="cut" />Make a clip</button></div>
        </aside>
      {/if}
    </div>
  {:else}
    {#each list as p (p.name)}
      {@const s = stands(p)}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="row session" role="link" tabindex="0" onclick={e => go("session/" + p.name, { behind: e.ctrlKey })} onkeydown={e => { if (e.key === "Enter") go("session/" + p.name); else if (e.key === "F2") naming = p.name; }} oncontextmenu={e => projectMenu(e, p, series, { rename: () => (naming = p.name) })}>
        <span class="no" style={tint(series.get(p.series)?.colour)}><Ring size={122} /><b>#{p.episode}</b></span>
        <span class="what"><strong title={called(p, series)}>{#if naming === p.name}<Rename value={called(p, series)} done={t => rename(p, t)} />{:else}{called(p, series)}{/if}</strong><small>{series.get(p.series)?.name}</small></span>
        <span class="dim">{short(p.created)}</span><span>{length(p)}</span>
        <span class="far" class:bad={p.failed} aria-hidden="true">{#each [1, 2, 3] as i}<i class:on={s.far >= i}></i>{/each}</span>
        <em class={s.how}>{s.say}</em>
        <button class="tool" aria-label="More" onclick={e => projectMenu(e, p, series, { rename: () => (naming = p.name), under: e.currentTarget })}><Icon name="more" size={20} /></button>
        <Icon name="right" />
      </div>
    {:else}<p class="note">{H.projects.length ? "Nothing here" : "Nothing yet. Streams, recordings and projects are listed here."}</p>{/each}
  {/if}
</div>
{/if}

<style>
  .all { padding: 28px 48px 40px; max-width: 2200px; margin: auto; }
  .head { display: flex; align-items: center; justify-content: space-between; min-height: 48px; }
  h1 { font-size: 42px; font-weight: 700; } .found h1 { display: none; }
  .find { width: 520px; height: 48px; border-radius: 16px; background: var(--panel); display: flex; align-items: center; gap: 11px; padding: 0 8px 0 17px; color: var(--dim); border: 2px solid transparent; }
  .find:focus-within { border-color: var(--marigold); }
  .find input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font-size: 16px; color: var(--text); user-select: text; } .find input::placeholder { color: var(--dim); }
  .found .find { width: 100%; height: 64px; border-radius: 20px; padding: 0 12px 0 19px; gap: 16px; } .found .find input { font-size: 23px; font-weight: 600; } .find > span { font-size: 15px; }
  .bar { display: flex; justify-content: space-between; align-items: flex-start; margin: 22px -2px 16px; gap: 20px; } .found .bar { margin: 16px -2px 20px; }
  .right { display: flex; gap: 8px; flex: none; align-items: center; margin-right: -6px; }
  .switch { display: flex; align-items: center; gap: 10px; color: var(--dim); padding: 0 8px; cursor: pointer; }
  .switch input { appearance: none; width: 38px; height: 22px; border-radius: 11px; background: var(--hover); position: relative; margin: 0; cursor: pointer; transition: background .15s; }
  .switch input::after { content: ""; position: absolute; left: 3px; top: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--dim); transition: left .15s; }
  .switch input:checked { background: var(--marigold); } .switch input:checked::after { left: 19px; background: var(--on-marigold); }

  .session { display: grid; grid-template-columns: 112px minmax(200px, 1fr) 124px 124px 124px 236px 36px 26px; gap: 16px; align-items: center; height: 88px; padding: 0 16px 0 8px; margin-bottom: 6px; border-radius: 20px; background: var(--panel); font-size: 16px; cursor: pointer; }
  .no { position: relative; height: 72px; border-radius: 14px; overflow: hidden; background: var(--c); color: var(--ring); } .no :global(svg) { position: absolute; left: 50px; top: -25px; } .no b { position: absolute; left: 13px; bottom: 9px; font: 800 24px/1 var(--head); color: var(--on); }
  .what { min-width: 0; padding-left: 6px; } .what strong { display: block; font: 700 20px/24px var(--head); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin-bottom: 5px; } .what small { color: var(--dim); font-size: 15px; }
  em { font-style: normal; font-weight: 600; font-size: 15px; }
  .far { display: flex; gap: 4px; } .far i { width: 34px; height: 5px; border-radius: 3px; background: var(--hover); } .far .on { background: var(--moss); } .bad .on { background: var(--red); }
  .note { color: var(--dim); font-size: 16px; padding: 24px 2px; }

  .split { display: grid; grid-template-columns: minmax(0, 1fr) 480px; gap: 24px; height: calc(100vh - 254px); }
  .hits { overflow: auto; } .hits.busy { opacity: .6; }
  .hit { display: flex; gap: 19px; width: 100%; text-align: left; min-height: 98px; padding: 17px 19px 12px; border-radius: 20px; margin-bottom: 6px; color: var(--dim); }
  .hit:hover { background: var(--panel); } .hit.on { background: var(--raised); color: var(--text); } .hit :global(svg) { margin-top: 3px; }
  .hit strong { display: block; font-weight: 500; font-size: 18px; line-height: 24px; margin-bottom: 7px; } .hit small { font-size: 14px; color: var(--dim); }
  mark { background: none; color: var(--marigold-text); }
  aside { padding: 12px; display: flex; flex-direction: column; min-height: 0; } aside h2 { font-size: 20px; margin: 14px 6px 6px; } aside small { margin: 0 6px 12px; color: var(--dim); font-size: 14px; }
  .pic { position: relative; aspect-ratio: 16/9; border-radius: 18px; overflow: hidden; background: var(--c); color: var(--ring); display: grid; place-items: center; flex: none; } .pic img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .near { flex: 1; overflow: auto; padding: 0 6px; font-size: 16px; color: var(--dim); user-select: text; } .near p { margin-bottom: 18px; } .here { color: var(--text); font-weight: 600; }
  .do { display: flex; gap: 6px; padding: 8px 2px 4px; } .do .btn { height: 42px; }
</style>
