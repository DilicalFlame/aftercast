<script>
  // It is over: what it was, and where to go from here.
  import { onMount } from "svelte";
  import { api } from "../lib/api.js";
  import { clock, count } from "../lib/time.js";
  import { size } from "../lib/projects.js";
  import { changed, close as shut, go, fail } from "../shell/shell.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Ring from "../ui/Ring.svelte";
  import { L, start, leave } from "./live.svelte.js";
  import { recorded } from "./times.js";
  let { kind } = $props();
  onMount(changed); // Home and the lists have a new one
  // What it was stays, though the engine goes.
  let v = $state.raw(L.v);
  $effect(() => { if (L.v && !L.v.gone && L.v.session === v.session) v = L.v; });
  let files = $derived(v.anchors.recordings ?? []);
  let long = $derived(kind === "record" ? v.rec_s || Math.max(0, ...files.map(f => recorded(files, f.stop ?? v.now) ?? 0))
    : v.live_since ? (Date.parse(v.anchors.yt_actual_end ?? v.log.findLast(e => e.type === "stream.ended")?.t ?? v.now) - Date.parse(v.live_since)) / 1000 : 0);
  let cut = $derived(v.state.retakes.reduce((n, [a, b]) => n + Math.max(0, (recorded(files, b) ?? 0) - (recorded(files, a) ?? 0)), 0));
  let marks = $derived(v.state.marks.length + v.state.notes.length);
  let asked = $derived(v.state.questions.filter(q => !q.support)), gave = $derived(v.state.questions.filter(q => q.support && q.support.kind !== "membership")), joined = $derived(v.state.questions.filter(q => q.support?.kind === "membership"));
  let facts = $derived([
    v.most_viewers ? [v.most_viewers.toLocaleString("en-IN"), "watching at most"] : null,
    asked.length ? [`${asked.filter(q => q.state === "answered").length} of ${asked.length}`, "questions answered"] : null,
    gave.length ? [gave.length, gave.length === 1 ? "Super Chat" : "Super Chats"] : null, joined.length ? [joined.length, joined.length === 1 ? "new member" : "new members"] : null,
    v.chapters.length ? [v.chapters.length, v.chapters.length === 1 ? "chapter" : "chapters"] : null, marks ? [marks, "marks and notes"] : null].filter(Boolean));
  let stopped = $derived(!["started", "reconnecting"].includes(v.state.obs_stream)), saved = $derived(!["started", "resumed", "paused"].includes(v.state.obs_record));
  let busy = $state(false);
  async function done(then) { // the last description goes out, then the engine rests
    busy = true;
    await leave();
    then();
  }
  const edit = () => done(() => { go(`editor/${v.session}`); shut(kind); });
</script>

{#if kind === "record"}
  <div class="rec">
    <header><span class="ring"><Ring size={620} /></span><b>{v.series.name} #{v.episode}</b><h1>Recorded</h1><p>{v.title ? v.title + ". " : ""}{cut >= 1 ? `${clock(long - cut)} kept from ${clock(long)}` : clock(long)}{v.rec?.bytes ? `, ${size(v.rec.bytes)}` : ""}.</p>
      <div><button class="btn big ink" disabled={busy || !saved} onclick={edit}><Icon name="film" size={18} />Edit it</button><button class="btn big ink" disabled={busy || !saved} onclick={() => start("record", { series: v.series.slug })}><Icon name="rec" size={18} />Record another</button></div></header>
    <div class="tiles">
      <button onclick={edit} disabled={busy}><Icon name="play" /><b>Watch it</b><small>From the start, in the editor</small></button>
      <button onclick={edit} disabled={busy}><Icon name="cut" /><b>{count(v.state.retakes.length, "bad take").replace(/^./, c => c.toUpperCase())}</b><small>{v.state.retakes.length ? "Already left out of the edit" : "Nothing was cut"}</small></button>
      <button onclick={edit} disabled={busy}><Icon name="star" /><b>{marks ? (marks === 1 ? "One mark or note" : `${marks} marks and notes`) : "No marks"}</b><small>{marks ? "They wait for you in the editor" : "M marks a moment while you record"}</small></button>
      <button onclick={() => done(() => { go(`session/${v.session}`); shut(kind); })} disabled={busy}><Icon name="folder" /><b>Everything about it</b><small>Its files and notes</small></button>
    </div>
  </div>
{:else}
  <div class="live {kind}"><span class="ring"><Ring size={900} /></span>
    <h1>That was<br>{clock(long)} {kind === "rehearse" ? "of rehearsing" : "live"}</h1>
    <p>{kind === "rehearse" ? "Nothing went to YouTube." : `${v.title || "It"} is saved here and on YouTube.`}</p>
    <dl>{#each facts as [n, what]}<div><dt>{n}</dt><dd>{what}</dd></div>{/each}</dl>
    <div class="do">{#if kind === "rehearse"}<button class="btn big ink" disabled={busy} onclick={() => done(() => go("live"))}><Icon name="live" size={18} />Go live for real</button><button class="btn big flat" disabled={busy} onclick={() => start("rehearse")}>Once more</button>
      {:else}<button class="btn big ink" disabled={busy || !saved} onclick={edit}>{busy ? "Putting it away" : "Edit this video"}</button><button class="btn big flat" disabled={busy} onclick={() => done(() => shut(kind))}>Leave it for later</button>{/if}</div>
    {#if kind === "live"}<ul>{#each [[stopped, "OBS stopped"], [saved, "Recording saved"], [v.state.ended, "YouTube ended the stream"], [v.state.last_push, "Description sent"]] as [ok, what]}{#if ok}<li><Icon name="check" size={17} />{what}</li>{/if}{/each}</ul>{/if}
  </div>
{/if}

<style>
  .live { position: relative; overflow: hidden; margin: 12px 16px 16px; height: calc(100% - 28px); min-height: 560px; border-radius: 32px; background: var(--red); color: var(--on-red); padding: clamp(28px, 7vh, 64px) 54px 30px; display: flex; flex-direction: column; } .live .ring { position: absolute; left: 44%; top: -40px; color: var(--red-ring); } .live.rehearse { background: var(--sky); color: var(--on-sky); } .rehearse .ring { color: var(--sky-ring); }
  .live > :not(.ring), header > :not(.ring) { position: relative; } h1 { font-size: clamp(64px, 7.4vw, 108px); line-height: 1; letter-spacing: -.03em; font-weight: 800; } p { font-size: 19px; font-weight: 600; margin-top: 26px; }
  dl { display: flex; flex-wrap: wrap; gap: 18px 44px; margin: clamp(24px, 6vh, 56px) 0; } dt { font: 800 38px/1.1 var(--head); } dd { margin: 4px 0 0; font-weight: 500; } .do { display: flex; gap: 8px; } .do .btn { height: 60px; font-size: 18px; border-radius: 20px; padding: 0 26px; }
  .ink { background: var(--on-red); color: var(--red); } .rehearse .ink { background: var(--on-sky); color: var(--sky); } .flat { color: inherit; } .flat:hover { background: #0002; color: inherit; }
  ul { list-style: none; padding: 0; margin: auto 0 0; display: flex; gap: 28px; font-weight: 600; } li { display: flex; gap: 9px; align-items: center; }
  .rec { padding: 12px 16px 16px; display: flex; flex-direction: column; gap: 14px; min-height: 100%; } header { position: relative; overflow: hidden; border-radius: 32px; background: var(--moss); color: var(--on-moss); padding: 34px 34px 44px; flex: 1; } header .ring { position: absolute; left: 48%; top: -90px; color: var(--moss-ring); } header b { font-size: 18px; } header h1 { margin-top: 20px; } header div { display: flex; gap: 8px; margin-top: 44px; } header .ink { background: var(--on-moss); color: var(--moss); height: 60px; border-radius: 20px; padding: 0 24px; }
  .tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; } .tiles button { background: var(--panel); border-radius: 26px; padding: 22px; text-align: left; height: 150px; display: flex; flex-direction: column; } .tiles button:hover { background: var(--raised); } .tiles b { font-size: 19px; margin-top: auto; } .tiles small { color: var(--dim); font-size: 14.5px; }
</style>
