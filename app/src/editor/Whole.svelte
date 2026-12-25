<script>
  // With nothing in hand: the whole video, its captions, voice, pauses and music.
  import { app, clock, change, setting, keepVideo, openPanel, start, toast, audio } from "./core.svelte.js";
  import { choose, pick, addClip, setTail, planBoard, dB, nameOf } from "./seq.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Choose from "../ui/Choose.svelte";
  import Num from "./Num.svelte";

  let P = $derived(app.P), Q = $derived(app.Q), full = $derived(app.V?.items.find(x => x.item.kind === "full"));
  let it = $derived(full?.item), picture = $derived(P.picture || !!Q?.seq.clips.some(c => Q.seq.tracks.find(t => t.id === c.track)?.kind === "video"));
  const cap = patch => keepVideo({ ...it, ...patch });
  let skin = $derived(it?.caption_skin === "words" ? "big" : it?.caption_skin ?? "plain"), lit = $derived(it?.caption_highlight ?? (it?.caption_skin === "words" ? "colour" : ""));
  let music = $derived(Q?.seq.clips.find(c => /music/i.test(Q.seq.tracks.find(t => t.id === c.track)?.name ?? "")));
  const addMusic = () => pick(true, a => { const T = Q.seq.tracks.filter(t => t.kind === "audio" && t.id !== "a1"), t = T.find(t => /music/i.test(t.name)) ?? T.at(-1); if (t) addClip(t.id, 0, a); }, { first: "music", at: 0 });
  let saved = $derived(P.pauses.max_s == null ? 0 : P.pz.reduce((s, x) => s + Math.max(0, x.quiet - x.left), 0));
</script>

<header><b>{picture ? "Whole video" : "Sound"}</b><small>{clock(P.length, 0)}{P.duration - P.length > 1 ? ", was " + clock(P.duration, 0) : ""}</small></header>
<div class="box">
  {#if it && picture}
    <Switch label="Captions" on={!!it.captions} set={v => cap({ captions: v })} />
    {#if it.captions}
      <div class="set"><span>Style</span><Choose value={skin} label="Style" options={[["plain", "Plain"], ["box", "In a box"], ["big", "Big"], ["yellow", "Yellow"]]} pick={v => cap({ caption_skin: v === "plain" ? undefined : v, caption_highlight: lit || undefined })} /></div>
      <div class="set"><span>The word said</span><Choose value={lit} label="The word said" options={[["", "Like the rest"], ["colour", "Coloured"], ["box", "In a box"], ["pop", "Larger"], ["underline", "Underlined"]]} pick={v => cap({ caption_highlight: v || undefined, caption_skin: skin === "plain" ? undefined : skin })} /></div>
    {/if}
  {/if}
  <h3>Your voice</h3>
  {#if app.S}<Switch label="Hum and echo taken out" on={!!app.S.clean} title="Done when the project is prepared" set={v => { setting({ clean: v }); if (v !== !!P.voice) toast("Done the next time you prepare it."); }} />{/if}
  <Switch label="One steady loudness" on={P.loudness != null} set={v => change("api/loudness", { lufs: v ? -16 : null })} />
  {#if P.loudness != null}<Slide label="Loudness" value={P.loudness} min={-30} max={-8} step={0.5} say={v => v + " LUFS"} title="YouTube plays at -14, podcasts at -16" onchange={v => change("api/loudness", { lufs: v })} />{/if}
  <h3>Pauses</h3>
  <div class="set"><span>Longest pause</span><button class="opens" onclick={() => openPanel("pauses")}>{P.pauses.max_s == null ? "As recorded" : P.pauses.max_s + " s"}<Icon name="right" size={16} /></button></div>
  {#if saved > 1}<div class="set"><span>Saves</span><b>{clock(saved, 0)}</b></div>{/if}
  <h3>Music</h3>
  {#if music}<div class="set"><button class="opens" onclick={() => choose(music.id)}><Icon name="music" size={16} />{nameOf(music)}</button><b>{dB(music.gain ?? 1)} dB</b></div>
  {:else}<button class="quiet strong" onclick={addMusic}><Icon name="plus" size={16} />Add music</button>{/if}
  {#if picture}<div class="set last"><span title="Pictures or music that last longer than what you said">Goes on after the end</span><Num plain value={Q?.seq.tail ?? 0} min={0} max={600} step={0.5} unit=" s" title="How long it goes on after the recording ends" onchange={setTail} /></div>
  {:else}
    <div class="card"><b>Make it a video</b><p>Pictures for every thought, found for what you say.</p><button class="btn small bare" disabled={!!app.job?.running || !app.A?.claude} title={app.A?.claude ? null : "Claude Code plans it, and it is not on this computer"} onclick={() => { openPanel("board"); planBoard(); }}>Find pictures</button></div>
  {/if}
</div>

<style>
  header { padding: 18px 16px 8px; background: none; height: auto; display: block; } header b { font: 600 20px var(--head); display: block; } small { color: var(--dim); font-size: 14px; }
  .box { flex: 1; min-height: 0; overflow-y: auto; padding: 0 16px 16px; display: grid; align-content: start; gap: 2px; scrollbar-width: thin; }
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 2px; } .last { margin-top: 12px; }
  .opens { display: flex; align-items: center; gap: 6px; font-weight: 600; min-width: 0; } .opens :global(svg) { color: var(--dim); } .opens:hover { color: var(--marigold-text); } .quiet { margin-left: -8px; }
  .card { margin-top: 16px; padding: 16px; border-radius: 18px; background: var(--marigold); color: var(--on-marigold); } .card b { font: 700 18px var(--head); } .card p { margin: 4px 0 12px; line-height: 1.35; } .card .btn { background: var(--on-marigold); color: var(--marigold); }
</style>
