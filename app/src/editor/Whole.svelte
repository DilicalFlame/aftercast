<script>
  // With nothing in hand: the video that is open, its captions, voice, pauses and music.
  import { app, esc, saveSeq, clock, doSeq, change, setting, keepVideo, openPanel, toast, audio, filmOf, ui } from "./core.svelte.js";
  import { copy, choose, pick, addClip, setTail, dB, nameOf, setStrip, stepOf, withStep } from "./seq.svelte.js";
  import { onlySide } from "./audio/sides.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Choose from "../ui/Choose.svelte";
  import Num from "./Num.svelte";
  import Short from "./Short.svelte";

  let P = $derived(app.P), Q = $derived(app.Q), full = $derived(filmOf(ui.film)), mine = $derived(ui.film !== "full"); // mine: a video of its own, not the whole
  let it = $derived(full?.item), picture = $derived(P.picture || !!Q?.seq.clips.some(c => Q.seq.tracks.find(t => t.id === c.track)?.kind === "video"));
  const cap = patch => keepVideo({ ...it, ...patch });
  let skin = $derived(it?.caption_skin === "words" ? "big" : it?.caption_skin ?? "plain"), lit = $derived(it?.caption_highlight ?? (it?.caption_skin === "words" ? "colour" : ""));
  let punch = $derived(Q?.seq.punch);
  let music = $derived(Q?.seq.clips.find(c => /music/i.test(Q.seq.tracks.find(t => t.id === c.track)?.name ?? "")));
  const addMusic = () => pick(true, a => { const T = Q.seq.tracks.filter(t => t.kind === "audio" && t.id !== "a1"), t = T.find(t => /music/i.test(t.name)) ?? T.at(-1); if (t) addClip(t.id, 0, a); }, { first: "music", at: 0 });
  async function room(on) { // heard once before it is switched on: a recording may have no quiet moment
    if (on) { const r = await fetch("media/room"); if (!r.ok) return toast(esc(await r.text()), true); }
    const s = copy(); if (on) s.room = true; else delete s.room; saveSeq(s);
  }
  let only = $derived(P.ready ? onlySide("") : null), sides = $derived(stepOf(Q?.seq.voice_chain, "sides")); // one side of the recording is silent
  let saved = $derived(P.pauses.max_s == null ? 0 : P.pz.reduce((s, x) => s + Math.max(0, x.quiet - x.left), 0));
</script>

<header><b class="say" title={mine ? it?.title : null}>{mine && it ? it.title : picture ? "Video" : "Sound"}</b><small>{clock(P.length, 0)}{P.duration - P.length > 1 ? ", was " + clock(P.duration, 0) : ""}</small></header>
<div class="box">
  {#if mine && it}<Short {it} recorded={!!P.picture} /><h3>Words on it</h3>{/if}
  {#if it && picture}
    <Switch label="Captions" on={!!it.captions} set={v => cap({ captions: v })} />
    {#if it.captions}
      <div class="set"><span>Style</span><Choose value={skin} label="Style" options={[["plain", "Plain"], ["box", "In a box"], ["big", "Big"], ["yellow", "Yellow"]]} pick={v => cap({ caption_skin: v === "plain" ? undefined : v, caption_highlight: lit || undefined })} /></div>
      <div class="set"><span>The word said</span><Choose value={lit} label="The word said" options={[["", "Like the rest"], ["colour", "Coloured"], ["box", "In a box"], ["pop", "Larger"], ["underline", "Underlined"]]} pick={v => cap({ caption_highlight: v || undefined, caption_skin: skin === "plain" ? undefined : skin })} /></div>
    {/if}
  {/if}
  {#if P.picture}
    <Switch label="Closer at each cut" on={!!punch} title="Your picture is a little larger from every other cut on, so a cut looks meant" set={v => doSeq({ do: "closer", size: v ? 1.12 : null })} />
    {#if punch}<Slide label="How close" value={Math.round(punch.sizes[1] * 100)} min={102} max={150} step={1} say={v => v + "%"} onchange={v => doSeq({ do: "closer", size: v / 100 })} />{/if}
  {/if}
  <h3>Your voice</h3>
  {#if app.S && !mine}<Switch label="Hum and echo taken out" on={!!app.S.clean} title="Done when the project is prepared" set={v => { setting({ clean: v }); if (v !== !!P.voice) toast("Done the next time you prepare it."); }} />{/if}
  <Switch label="One steady loudness" on={P.loudness != null} set={v => change("api/loudness", { lufs: v ? -16 : null })} />
  {#if P.loudness != null}<Slide label="Loudness" value={P.loudness} min={-30} max={-8} step={0.5} say={v => v + " LUFS"} title="YouTube plays at -14, podcasts at -16. Export measures it" onchange={v => change("api/loudness", { lufs: v })} />{/if}
  {#if only && !sides}<button class="card" title="Your voice is then in both ears" onclick={() => setStrip("voice", { chain: withStep(Q?.seq.voice_chain, "sides", { how: only }) })}><Icon name="swap" /><span><b>{only === "left" ? "Left" : "Right"} to both</b><small>Only the {only} side of it has sound</small></span></button>{/if}
  <Switch label="Fill the holes with the room" on={!!Q?.seq.room} title="Where your voice waits, is silenced or is cut, the quiet sound of your room goes on" set={room} />
  <div class="set"><span>Its sound</span><button class="opens" title="Tone, evenness, sides" onclick={() => (ui.strip = "voice")}>{Q?.seq.voice_chain?.length ? "Changed" : "As recorded"}<Icon name="right" size={16} /></button></div>
  <h3>Pauses</h3>
  <div class="set"><span>Longest pause</span><button class="opens" onclick={() => openPanel("pauses")}>{P.pauses.max_s == null ? "As recorded" : P.pauses.max_s + " s"}<Icon name="right" size={16} /></button></div>
  {#if saved > 1}<div class="set"><span>Saves</span><b>{clock(saved, 0)}</b></div>{/if}
  <h3>Music</h3>
  {#if music}<div class="set"><button class="opens" title={nameOf(music)} onclick={() => choose(music.id)}><Icon name="music" size={16} /><span>{nameOf(music)}</span></button><b>{dB(music.gain ?? 1)} dB</b></div>
  {:else}<button class="quiet strong" onclick={addMusic}><Icon name="plus" size={16} />Add music</button>{/if}
  {#if picture}<div class="set last"><span title="Pictures or music that last longer than what you said">Goes on after the end</span><Num plain value={Q?.seq.tail ?? 0} min={0} max={600} step={0.5} unit=" s" title="How long it goes on after the recording ends" onchange={setTail} /></div>
  {:else}
    <button class="card" onclick={() => openPanel("pictures")}><Icon name="pic" /><span><b>Make it a video</b><small>Pictures from your library, or one cover for all of it</small></span></button>
  {/if}
</div>

<style>
  header { padding: 18px 16px 8px; background: none; height: auto; display: block; } header b { font: 600 20px/1.25 var(--head); display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 14px; }
  .box { flex: 1; min-height: 0; overflow-y: auto; padding: 0 16px 16px; display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 2px; }
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 2px; } .last { margin-top: 12px; }
  .opens { display: flex; align-items: center; gap: 6px; font-weight: 600; min-width: 0; } .opens span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .opens :global(svg) { color: var(--dim); } .opens:hover { color: var(--marigold-text); } .quiet { margin-left: -8px; }
  .card { margin-top: 16px; padding: 14px 16px; border-radius: 18px; background: var(--raised); display: flex; gap: 12px; text-align: left; } .card:hover { background: var(--hover); } .card b { font: 700 17px var(--head); display: block; } .card small { line-height: 1.3; }
</style>
