<script>
  import { api, project } from "../lib/api.js";
  import { seriesOf, stands, tint, title as called } from "../lib/projects.js";
  import { cap, clock, count, day } from "../lib/time.js";
  import { shell, go, fail, changed } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Rename from "../ui/Rename.svelte";
  import Ring from "../ui/Ring.svelte";
  import Broken from "../settings/Broken.svelte";
  import { P, load } from "../settings/prefs.svelte.js";
  import { menu } from "../ui/Menu.svelte";
  import { open, projectMenu } from "./project.js";

  let { on } = $props();
  let H = $state.raw(null), top = $state.raw(null), pick = $state(null);
  let wide = $state(0), high = $state(0);
  // Asked again whenever Home is looked at: other tabs and the command line change it.
  $effect(() => { shell.changes; if (on) look(); });
  // Without its settings file nothing can be shown: then that is what is said.
  const look = () => api("/api/projects").then(got => { H = got; P.broken = ""; }, async e => { await load(); if (!P.broken) fail(e); });

  let series = $derived(seriesOf(H)), naming = $state(null);
  // A rehearsal is not something to edit; Past sessions has them.
  let recent = $derived(H?.projects.filter(p => !p.rehearsal).toSorted((a, b) => b.touched - a.touched) ?? []);
  let last = $derived(recent.find(p => p.lines && !p.live) ?? recent[0]);
  // A row more than the window holds, the place to drop a file last. Past sessions has the rest.
  let across = $derived(Math.max(1, Math.floor((Math.min(wide, 2200) - 80) / 276))), room = $derived(across * Math.max(2, Math.floor((high - 600) / 268) + 1) - 1);
  let all = $derived(recent.filter(p => (pick ? p.series === pick : p !== last))), rest = $derived(all.slice(0, room));
  // Going live and recording both open in the current series, which comes first.
  let next = $derived.by(() => { const s = H && series.get(H.series.find(s => s.slug !== "rehearse")?.slug); return s ? `${s.name}, episode ${s.next}` : ""; });

  $effect(() => { const n = last?.name; if (on && n) api(project(n) + "/api/project/whole").then(P => (top = P), () => (top = null)); });
  let sum = $derived.by(() => {
    if (!last) return "";
    if (!top?.ready || top.name !== last.name) return last.clips ? "Ready to prepare." : "No recording yet.";
    const f = top.found, n = f.retakes.length + f.mumbles.length + f.cues.length + f.slow.length;
    return `${clock(top.length)} kept from ${clock(top.duration)}.${n ? ` ${cap(count(n, "thing"))} to check.` : ""}`;
  });

  const title = p => called(p, series);
  async function rename(p, title) {
    naming = null;
    if (title) await api("/api/projects/rename", { name: p.name, title }).then(changed, fail);
  }
  const menuOf = (e, p, rename = true) => projectMenu(e, p, series, rename && { rename: () => (naming = p.name) });
  const begin = e => menu(e, [["New project", () => go("new"), { icon: "plus" }], ["New series", () => (shell.over = { kind: "series" }), { icon: "folderplus" }], null, ["Go live", () => go("live"), { icon: "live" }], ["Record", () => go("record"), { icon: "rec" }], ["Rehearse", () => go("rehearse"), { icon: "play" }], null, ["Past sessions", () => go("sessions"), { icon: "folder" }], ["Library", () => go("library"), { icon: "pic" }], null, ["Export several projects", () => (shell.over = { kind: "export" }), { icon: "up" }]]);
  function keys(e, p) {
    if (e.key === "F2") naming = p.name;
    else if (e.key === "Enter" && e.ctrlKey) open(p, true);
    else if (e.key === "Delete") shell.over = { kind: "delete", p, name: title(p), colour: series.get(p.series)?.colour };
    else return;
    e.preventDefault();
  }
  // A recording dropped anywhere on Home starts a project with it.
  const dropped = e => { if (e.dataTransfer?.files.length) { e.preventDefault(); shell.over = { kind: "new", files: [...e.dataTransfer.files], series: pick ?? undefined }; } };
  const under = p => {
    if (p.stream && p.seconds) return `Recorded ${day(p.created)}, ${clock(p.seconds)}`;
    const s = series.get(p.series)?.name ?? "";
    return p.clips && !p.cover ? `${s}, sound only` : `${s}, episode ${p.episode}`;
  };
  const told = p => { const s = stands(p); return s.far === 3 ? [p.shorts ? `Exported, with ${p.shorts} ${p.shorts === 1 ? "short" : "shorts"}` : "Exported", ""] : [s.say, s.how === "next" && p.lines ? "" : s.how]; };
  // A sound's picture: bars that are always the same for the same project.
  const bars = name => { let h = 7; for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0; return Array.from({ length: 41 }, (_, i) => { h = (h * 1103515245 + 12345) >>> 0; return 5 + Math.abs(Math.sin(i / 3.1)) * 22 + (h >>> 16) % 14; }); };
</script>

<svelte:window bind:innerWidth={wide} bind:innerHeight={high} />

{#if P.broken}<Broken fixed={look} />
{:else if H && !H.projects.length}
<div class="home none" role="presentation" ondrop={dropped} oncontextmenu={begin}>
  <div class="head"><h1>What are you making?</h1></div>
  <button class="block red" onclick={() => go("live")}><span class="ring"><Ring size={490} /></span><Icon name="live" size={34} width={2} /><b>Go live</b><span>Your stream, the chat and your overlays in one place</span></button>
  <button class="block marigold" onclick={() => go("record")}><span class="ring"><Ring size={490} /></span><Icon name="rec" size={34} width={2} /><b>Record</b><span>Record a lesson, a diary or your screen</span></button>
  <button class="drop" onclick={() => go("new")}><Icon name="plus" size={30} /><b>Drop a recording here</b><small>Sound or video, any length</small></button>
  <div class="first"><h2>Make a series first</h2><p>A series keeps its own name, episode numbers, colour, language and description. Every stream and recording goes in one.</p>
    <button class="btn raised" onclick={() => (shell.over = { kind: "series" })}><Icon name="plus" />Make a series</button></div>
</div>
{:else if H}
<div class="home" role="presentation" ondrop={dropped} oncontextmenu={begin}>
  <div class="head">
    <h1>{last ? "Pick up where you left off" : "Start something"}</h1>
    <button class="btn" onclick={() => go("sessions")}><Icon name="folder" />Past sessions</button>
    <button class="btn" onclick={() => go("library")}><Icon name="pic" size={19} />Library</button>
    <button class="btn raised" onclick={() => go("new")}><Icon name="plus" size={19} />New project</button>
  </div>

  <div class="start" class:fresh={!last}>
    {#if last}
      <!-- Among blocks that are buttons, all of it opens. -->
      <section class="last" role="presentation" style={tint(series.get(last.series)?.colour)} onclick={e => e.target.closest("button") || open(last, e.ctrlKey)} oncontextmenu={e => menuOf(e, last, false)}>
        {#if last.cover}<img src="{project(last.name)}/media/cover?v={last.touched}" alt="">{:else}<div class="pic"><Ring size={420} /></div>{/if}
        <div class="fade"></div>
        <div class="words">
          <p class="of">{series.get(last.series)?.name}</p>
          <h2 title={title(last)}>{title(last)}</h2>
          <p class="sum">{sum}</p>
          <button class="btn big next" onclick={() => open(last)}>Keep editing</button>
          {#if last.lines}<button class="btn big raised" onclick={() => go(`editor/${last.name}/export`)}>Export</button>{/if}
        </div>
      </section>
    {/if}
    <div class="live">
      <div class="block red">
        <span class="ring"><Ring size={330} /></span>
        <button class="all" onclick={() => go("live")}><Icon name="live" size={32} width={2} /><b>Go live</b><span>{next}</span></button>
      </div>
      <div class="side">
        <button class="block sky" onclick={() => go("rehearse")}><span class="ring"><Ring size={190} /></span><b>Rehearse</b><span>With pretend viewers</span></button>
        <button class="block moss" onclick={() => go("overlays")}>
          <svg class="stack" viewBox="0 0 114 103" width="114" height="103" aria-hidden="true">
            {#each [[70, "#aeddb7"], [50, "#c3e7ca"], [31, "#ddf3e1"]] as [y, fill]}<path d="M57 {y - 23}L105 {y}L57 {y + 23}L9 {y}Z" {fill} stroke="var(--moss)" stroke-width="16" stroke-linejoin="round" /><path d="M57 {y - 23}L105 {y}L57 {y + 23}L9 {y}Z" {fill} stroke={fill} stroke-width="8" stroke-linejoin="round" />{/each}
          </svg><b>Overlays</b><span>Over your stream</span></button>
      </div>
    </div>
    <button class="block marigold" onclick={() => go("record")}><span class="ring"><Ring size={230} /></span><b>Record</b><span>{next}</span></button>
  </div>

  <div class="series" role="group" aria-label="Series">
    {#each [[null, "Everything"], ...[...series.values()].filter(s => H.projects.some(p => p.series === s.slug)).map(s => [s.slug, s.name])] as [slug, name]}
      <button aria-pressed={pick === slug} onclick={() => (pick = slug)} ondblclick={() => slug && go("series/" + slug)}>{name}</button>
    {/each}
    {#if pick}<button class="see" onclick={() => go("series/" + pick)}>See the series<Icon name="right" size={16} /></button>{/if}
  </div>

  <div class="cards">
    {#each rest as p (p.name)}
      {@const [say, how] = told(p)}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="card" role="link" tabindex="0" onclick={e => open(p, e.ctrlKey)} onauxclick={e => e.button === 1 && open(p, true)} oncontextmenu={e => menuOf(e, p)} onkeydown={e => e.key === "Enter" && !e.ctrlKey ? open(p) : keys(e, p)}>
        <span class="pic" style={tint(series.get(p.series)?.colour)}>
          {#if p.cover}<img src="{project(p.name)}/media/cover?v={p.touched}" alt="" loading="lazy">
          {:else}<span class="ring"><Ring size={p.clips ? 200 : 220} /></span><b class:up={p.clips}>{p.episode}</b>
            {#if p.clips}<span class="wave">{#each bars(p.name) as h}<i style:height="{h}px"></i>{/each}</span>{/if}
          {/if}
        </span>
        <strong title={title(p)}>{#if naming === p.name}<Rename value={title(p)} done={t => rename(p, t)} />{:else}{title(p)}{/if}</strong><small>{under(p)}</small><em class={how}>{say}</em>
      </div>
    {/each}
    <button class="drop" onclick={() => go("new")}><Icon name="plus" size={30} /><b>Drop a recording here</b><small>Sound or video, any length</small></button>
  </div>
  {#if all.length > room}<button class="btn raised all-of" onclick={() => go("sessions" + (pick ? "?series=" + pick : ""))}>Show more</button>{/if}
</div>
{/if}

<style>
  .home { padding: 30px 48px 32px; max-width: 2200px; margin: auto; }
  .head { display: flex; gap: 4px; align-items: center; height: 44px; margin-bottom: 26px; }
  .head h1 { font-size: 42px; font-weight: 700; flex: 1; letter-spacing: -.2px; }
  .head .raised { margin-left: 8px; }

  .start { display: grid; grid-template: 240px 136px / minmax(0, 952fr) minmax(420px, 536fr); gap: 16px; }
  .fresh { grid-template: 240px / 2fr 1fr; } .fresh .marigold { justify-content: flex-end; padding-bottom: 32px; }
  .last { grid-row: 1 / 3; position: relative; overflow: hidden; border-radius: 30px; background: var(--panel); cursor: pointer; } .last:hover { background: var(--raised); } .last:hover .fade { background: linear-gradient(90deg, transparent, var(--raised) 98%); }
  .last > img, .last > .pic { position: absolute; left: 0; top: 0; width: 73.5%; height: 100%; object-fit: cover; }
  .last > .pic { background: var(--c); color: var(--ring); display: grid; place-items: center; overflow: hidden; padding-right: 220px; }
  .fade { position: absolute; left: 15.7%; right: 26.4%; top: 0; bottom: 0; background: linear-gradient(90deg, transparent, var(--panel) 98%); }
  .words { position: absolute; left: 49.4%; right: 28px; bottom: 58px; }
  .of { color: var(--marigold-text); font-weight: 600; font-size: 16px; }
  .words h2 { font-size: 50px; font-weight: 800; margin: 3px 0 10px; letter-spacing: -.3px; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .sum { color: var(--dim); font-size: 16px; margin-bottom: 26px; }
  .words .btn { margin-right: 6px; }

  .block { position: relative; display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-start; overflow: hidden; text-align: left; border-radius: 30px; min-width: 0; }
  .block b { font: 800 44px/1.1 var(--head); display: block; position: relative; }
  .block > span:last-child, .all span { font-weight: 500; font-size: 16px; position: relative; white-space: nowrap; }
  .ring { position: absolute; pointer-events: none; }
  .red { background: var(--red); color: var(--on-red); }
  .sky { background: var(--sky); color: var(--on-sky); }
  .moss { background: var(--moss); color: var(--on-moss); }
  .marigold { background: var(--marigold); color: var(--on-marigold); padding: 32px 30px 0; }
  .red .ring { color: var(--red-ring); right: -128px; top: 10px; }
  .sky .ring { color: var(--sky-ring); right: -68px; top: -24px; }
  .marigold .ring { color: var(--marigold-ring); right: -24px; top: 22px; }
  .block:is(button):hover, .red:has(.all:hover) { filter: brightness(1.05); }

  .live { display: grid; grid-template-columns: 1fr 1fr; min-width: 0; gap: 12px; }
  .all { position: absolute; inset: 0; padding: 28px 30px 32px; text-align: left; display: flex; flex-direction: column; align-items: flex-start; }
  .all b { font-size: 56px; margin-top: auto; }  .all span { white-space: normal; }
  .side { display: grid; grid-template-rows: 1fr 1fr; gap: 12px; min-width: 0; }
  .side .block { border-radius: 28px; padding: 22px 22px 0; }
  .side b { font-size: 30px; margin-bottom: 9px; }
  .side span:last-child { font-size: 15px; }
  .stack { position: absolute; right: -14px; bottom: -34px; }

  .series { display: flex; flex-wrap: wrap; gap: 4px; margin: 24px 0 18px; }
  .series button { height: 38px; padding: 0 18px; border-radius: 19px; font-weight: 600; color: var(--dim); }
  .series button:hover { background: var(--panel); color: var(--text); }
  .series button[aria-pressed="true"] { background: var(--text); color: var(--page); }

  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 16px; }
  .card { cursor: pointer; text-align: left; background: var(--panel); border-radius: 24px; overflow: hidden; height: 252px; display: flex; flex-direction: column; min-width: 0; }
  .card:hover { background: var(--raised); }
  .card .pic { background: var(--c); color: var(--on); position: relative; height: 142px; flex: none; overflow: hidden; display: block; margin-bottom: 14px; }
  .card img { width: 100%; height: 100%; object-fit: cover; }
  .card .pic .ring { color: var(--ring); right: -42px; top: -30px; }
  .card .pic b { position: absolute; left: 20px; bottom: 12px; font: 800 52px/1.1 var(--head); }
  .card .pic b.up { left: 18px; top: 14px; bottom: auto; font-size: 44px; }
  .wave { position: absolute; left: 19px; bottom: 16px; height: 44px; display: flex; align-items: center; gap: 3px; }
  .wave i { width: 3px; border-radius: 2px; background: currentColor; }
  .card strong { font: 700 20px/22px var(--head); }
  .card > *:not(.pic) { padding: 0 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: none; }
  .card small { color: var(--dim); font-size: 14px; margin: 4px 0 12px; }
  .card em { font-style: normal; font-weight: 600; font-size: 14px; }
  .card em.red { background: none; color: var(--red); }
  .all-of { display: flex; margin: 20px auto 0; }
  .see { margin-left: auto; display: flex; align-items: center; gap: 6px; }

  .none { display: grid; grid-template: 54px 380px 260px / 1fr 1fr; gap: 16px; }
  .none .head { grid-column: 1 / 3; height: 44px; }
  .none .block { padding: 30px 31px 28px; justify-content: flex-end; } .none .block > :global(svg) { position: absolute; left: 32px; top: 30px; }
  .none .block b { font-size: 56px; margin-bottom: 8px; } .none .block > span:last-child { font-size: 17px; }
  .none .red .ring, .none .marigold .ring { right: -130px; top: 38px; }
  .none .drop { height: 100%; border-radius: 30px; } .none .drop b { font: 700 26px var(--head); }
  .first { background: var(--panel); border-radius: 30px; padding: 30px 32px; display: flex; flex-direction: column; align-items: flex-start; } .first h2 { font-size: 26px; margin-bottom: 8px; }
  .first p { color: var(--dim); font-size: 16px; max-width: 580px; } .first .btn { margin-top: auto; }
  .drop { height: 252px; border-radius: 24px; border: 1.5px dashed var(--faint); display: flex; flex-direction: column; align-items: center; justify-content: center; color: var(--dim); }
  .drop :global(svg) { color: var(--marigold-text); margin-bottom: 8px; }
  .drop b { font-size: 18px; font-weight: 600; color: var(--text); margin-bottom: 6px; } .drop small { font-size: 14px; }
  .drop:hover { background: var(--panel); }
</style>
