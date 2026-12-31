<script>
  import { api } from "../lib/api.js";
  import { LANGUAGES, language, length, seriesOf, size, stands, tint, title as called } from "../lib/projects.js";
  import { short } from "../lib/time.js";
  import { shell, go, close, name as nameTab, fail, changed, say } from "../shell/shell.svelte.js";
  import { read } from "../shell/places.js";
  import { projectMenu } from "../home/project.js";
  import Choose from "../ui/Choose.svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import Rename from "../ui/Rename.svelte";
  import Ring from "../ui/Ring.svelte";
  import Swatches from "../ui/Swatches.svelte";

  let { id, on, place } = $props();
  let slug = $derived(read(place).rest[0]);
  let H = $state.raw(null), S = $state.raw(null), naming = $state(false), words = $state(null), removing = $state(false), typed = $state("");
  $effect(() => { shell.changes; if (!on) return; api("/api/projects").then(g => (H = g), fail); api("/api/series?slug=" + encodeURIComponent(slug)).then(g => (S = g), fail); });
  $effect(() => { if (S) nameTab(id, S.name); });
  let series = $derived(seriesOf(H)), colour = $derived(S?.colour ?? series.get(slug)?.colour), eps = $derived(H?.projects.filter(p => p.series === slug) ?? []);
  let facts = $derived(S && [`${S.episodes} ${S.episodes === 1 ? "episode" : "episodes"}`, S.seconds > 3600 && `${Math.round(S.seconds / 3600)} ${S.seconds < 5400 ? "hour" : "hours"} recorded`, S.since && "since " + new Date(S.since).toLocaleDateString("en-GB", { month: "long", year: "numeric" })].filter(Boolean).join(", "));
  const set = v => api("/api/series", { slug, ...v }).then(g => { S = g; changed(); }, fail);
  function keepWords() { if (words !== null) set({ words: words.split(",") }); words = null; }
  const PAUSES = [[0, "As they are"], [1.5, "Longest 1.5 s"], [1, "Longest 1 s"], [0.6, "Longest 0.6 s"], [0.4, "Longest 0.4 s"]];
  let pauses = $derived(S && !PAUSES.some(p => p[0] === (S.pause_max_s ?? 0)) ? [...PAUSES, [S.pause_max_s, `Longest ${S.pause_max_s} s`]] : PAUSES);
  async function away() {
    try { await api("/api/series/remove", { slug, episodes: S.episodes }); const n = S.name; removing = false; close(id); changed(); say(`${n} is gone`); } catch (e) { fail(e); }
  }
</script>

{#if S && H}
<div class="all">
  <header style={tint(colour)}>
    <Ring size={560} />
    <h1>{#if naming}<Rename value={S.name} done={n => { naming = false; if (n) set({ name: n }); }} />{:else}<span title={S.name}>{S.name}</span>{/if}</h1>
    <p>{facts}</p>
    <div><button class="btn stop" onclick={() => go("live?series=" + slug)}><Icon name="live" width={2} />Go live, #{S.next}</button><button class="btn next" onclick={() => go("record?series=" + slug)}><Icon name="rec" />Record, #{S.next}</button></div>
  </header>

  <section>
    <div class="top"><h2>Episodes</h2>{#if eps.length > 6}<button class="btn" onclick={() => go("sessions?series=" + slug)}>See all {eps.length}</button>{/if}</div>
    {#each eps.slice(0, 6) as p (p.name)}
      {@const s = stands(p)}
      <button class="row ep" style={tint(colour)} onclick={() => go("session/" + p.name)} oncontextmenu={e => projectMenu(e, p, series)}>
        <b>#{p.episode}</b><span><strong title={called(p, series)}>{called(p, series)}</strong><small>{[short(p.created), length(p)].filter(Boolean).join(", ")}</small></span><em class={s.how}>{s.say}</em>
      </button>
    {:else}<p class="dim none">No episodes yet</p>{/each}
  </section>

  <aside>
    <div class="panel gets">
      <h3>What every episode gets</h3>
      <div title="The text every description starts with. It is a file you can edit."><span>Description</span><b>{S.description ? "Its own" : "The usual one"}</b></div>
      <div><span>Spoken in</span><Choose label="Spoken in" value={S.language} options={LANGUAGES.some(l => l[0] === S.language) ? LANGUAGES : [...LANGUAGES, [S.language, language(S.language)]]} pick={v => set({ language: v })} /></div>
      <div title="Names and terms to listen for, with commas between"><span>Words to expect</span>
        <!-- svelte-ignore a11y_autofocus -->
        {#if words !== null}<input class="field" autofocus bind:value={words} placeholder="Rust, cargo, tokio" onblur={keepWords} onkeydown={e => { if (e.key === "Enter") keepWords(); else if (e.key === "Escape") words = null; }}>
        {:else}<button class="words" onclick={() => (words = S.words.join(", "))}>{S.words.length ? S.words.slice(0, 3).join(", ") + (S.words.length > 3 ? `, ${S.words.length - 3} more` : "") : "Add some"}</button>{/if}</div>
      <div><span>Pauses when editing</span><Choose label="Pauses when editing" value={S.pause_max_s ?? 0} options={pauses} pick={v => set({ pause_max_s: v })} /></div>
      <div><span>Colour</span><Swatches size={24} value={colour} pick={c => set({ colour: c })} /></div>
    </div>
    <div class="panel then"><h3>Next is #{S.next}</h3>
      <button class="btn" onclick={() => (naming = true)}><Icon name="note" />Rename the series</button>{#if !S.main}<button class="btn" onclick={() => { typed = ""; removing = true; }}><Icon name="trash" />Remove it</button>{/if}</div>
  </aside>
</div>

{#if removing}
  <Dialog label="Remove {S.name}" width={620} close={() => (removing = false)}>
    <form class="gone" onsubmit={e => { e.preventDefault(); away(); }}>
      <h2>Remove {S.name}?</h2>
      {#if S.episodes}<p>{S.episodes === 1 ? "Its episode goes" : `All ${S.episodes} episodes go`} with it: the recordings kept in them, the edits and the exports. {size(S.bytes)} comes back.</p>
        <small>What you sent to YouTube stays there. This cannot be taken back.</small>
        <label class="label" for="rs">Type {S.name} to remove it</label><input id="rs" class="field" bind:value={typed} autocomplete="off">
      {:else}<p>It has no episodes, so nothing else goes.</p>{/if}
      <div class="foot"><button type="button" class="btn raised bare" onclick={() => (removing = false)}>Keep it</button><button class="btn stop" disabled={S.episodes > 0 && typed.trim() !== S.name}><Icon name="trash" />Remove</button></div>
    </form>
  </Dialog>
{/if}
{/if}

<style>
  .all { padding: 12px 16px 22px; display: grid; grid-template-columns: minmax(0, 964fr) minmax(420px, 588fr); gap: 24px 16px; max-width: 2200px; margin: auto; }
  header { grid-column: 1 / 3; position: relative; overflow: hidden; height: 250px; border-radius: 30px; background: var(--c); color: var(--on); padding: 40px 32px 22px; display: flex; flex-direction: column; }
  header > :global(svg) { position: absolute; left: 52%; top: -120px; color: var(--ring); } header > * { position: relative; }
  h1 { font-size: 78px; font-weight: 800; line-height: 80px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } header p { font-size: 18px; font-weight: 500; margin: 12px 4px 0; } header div { margin-top: auto; display: flex; gap: 8px; }
  header .btn { height: 54px; border-radius: 17px; font-size: 18px; padding: 0 22px 0 18px; }
  h2 { font-size: 24px; } h3 { font-size: 20px; } .top { display: flex; justify-content: space-between; align-items: center; height: 44px; margin: -6px 0 4px 16px; }
  .ep { width: 100%; height: 74px; border-radius: 20px; background: var(--panel); display: grid; grid-template-columns: 68px 1fr auto; gap: 16px; align-items: center; text-align: left; padding: 0 20px; margin-bottom: 8px; }
  .ep b { font: 800 26px var(--head); color: var(--ct); } .ep span { min-width: 0; } .ep strong { display: block; font: 600 18px/22px var(--ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin-bottom: 3px; } .ep small { font-size: 14px; color: var(--dim); } em { font-style: normal; font-weight: 600; } .none { padding: 16px; }
  aside { display: grid; gap: 14px; align-content: start; } .gets { padding: 18px 24px 6px; } .gets h3 { margin-bottom: 14px; }
  .gets div:not(:global([role])) { display: flex; justify-content: space-between; align-items: center; height: 50px; border-top: 1px solid var(--line); font-size: 16px; gap: 20px; } .gets h3 + div { border: 0 !important; } .gets > div > span { flex: none; } .gets b { font-weight: 600; font-size: 15px; } .gets :global(.choose) { margin-right: -8px; font-size: 15px; }
  .words { font-weight: 600; font-size: 15px; height: 34px; padding: 0 8px; margin-right: -8px; border-radius: 10px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .words:hover { background: var(--raised); } .gets .field { height: 38px; font-size: 15px; border-radius: 12px; }
  .then { padding: 18px 8px 10px 24px; } .then .btn { margin: 10px 8px 0 -12px; padding: 0 12px; }
  .gone { padding: 27px 32px 26px; } .gone h2 { font-size: 28px; margin: 0 50px 22px 0; } .gone p { font-size: 17px; margin-bottom: 8px; } .gone small { color: var(--dim); font-size: 14px; } .gone .label { margin-top: 24px; } .foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 26px; }
</style>
