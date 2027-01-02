<script>
  // Say something to the video as it plays: it goes on the track for your voice, where you said
  // it. Once more puts the new one in the place of the last. Anything that stops the video ends it.
  import { onMount } from "svelte";
  import { api, app, audio, ax, doSeq, fail, play, seekTo, toast, ui, un } from "../core.svelte.js";
  import { everyFrame } from "../frames.js";
  import { hint } from "../../ui/actions.svelte.js";
  import { hearClip } from "../seq/change.js";
  import { clipById } from "../seq/clips.svelte.js";
  import Choose from "../../ui/Choose.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { dim } from "./graph.js";
  import { listen, microphones, placed } from "./recorder.js";

  const FILM = [["0", "Silent"], ["0.15", "Low"], ["1", "As it is"]];
  let mics = $state([]), mic = $state(localStorage.getItem("mic") ?? ""), film = $state(localStorage.getItem("mic-film") ?? "0.15");
  let now = $state("off"), count = $state(0), said = $state(0), error = $state(""), known = $state(false), bar = $state(), takes = $state(0);
  let last = $state(null); // the second of the video the last one began at
  let m = null, seen = [], start = 0, timer = 0, was = "", again = false;

  async function open(id) {
    m?.close(); m = null; error = "";
    try { m = await listen(id).catch(e => (id && e.name === "OverconstrainedError" ? listen("") : Promise.reject(e))); mics = await microphones(); known = m.measured; now = "ready"; }
    catch (e) { now = "off"; error = e.name === "NotAllowedError" ? "Aftercast may not use the microphone. Allow it in Windows, under Privacy, Microphone." : "No microphone was found. Plug one in and press Look again."; }
  }
  const choose = id => { mic = id; localStorage.setItem("mic", id); open(id); };
  onMount(() => {
    open(mic);
    const stop = everyFrame(() => {
      if (m && bar) bar.style.transform = `scaleX(${Math.min(1, Math.max(0, 1 + (20 * Math.log10(m.level || 1e-5)) / 54)).toFixed(3)})`;
      if (now !== "recording") return;
      if (audio.paused) return end();
      if (!audio.waiting) seen.push([m.now, ax(audio.currentTime)]); said = ax(audio.currentTime) - start;
    });
    return () => { stop(); clearTimeout(timer); dim(1); m?.close(); if (now === "recording") audio.pause(); };
  });
  // Three, two, one; then the video plays and everything said is kept.
  function begin(more) {
    again = more; audio.pause(); if (more && last != null) seekTo(un(last)); start = last = ax(audio.currentTime); said = 0; now = "counting"; count = 3;
    const tick = () => { if (--count > 0) return (timer = setTimeout(tick, 800)); seen = []; dim(+film); m.begin(); play(); now = "starting"; timer = setTimeout(() => (now = "recording"), 60); };
    timer = setTimeout(tick, 800);
  }
  const halt = () => { clearTimeout(timer); now = "ready"; };
  async function end() {
    now = "sending"; dim(1);
    const got = seen.length && placed(m.end(), seen, start, m.late); if (!got) { now = "ready"; return toast("Nothing was recorded.", true); }
    try {
      const day = new Date(), two = n => String(n).padStart(2, "0"), name = `Voice ${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())} ${two(day.getHours())}.${two(day.getMinutes())}.${two(day.getSeconds())}.wav`;
      const { file } = await api("api/import?voice=true&name=" + encodeURIComponent(name), got.blob);
      const track = app.Q.seq.tracks.some(t => t.id === "a1") ? "a1" : undefined; if (again && clipById(was)) await doSeq({ do: "remove", ids: [was] }); // all of it, though this one is shorter
      const made = await doSeq({ do: "overwrite", what: { file, label: `Take ${++takes}`, kind: "audio", len: got.long, sound: true, here: true, heard: "voice" }, at: got.at, track });
      seekTo(un(got.at)); was = made?.[0] ?? ""; if (made && un(got.at) < app.P.duration - 0.05) hearClip(made[0]);
    } catch (e) { fail(e); }
    now = "ready";
  }
  async function measure() {
    now = "measuring"; const v = await m.measure().catch(() => null); known = m.measured; now = "ready";
    toast(v == null ? "The clicks were not heard. Turn the speakers up, take the headphones off and try again." : `${Math.round(v * 1000)} ms, and it is taken off from now on.`, v == null);
  }
  const busy = $derived(!["ready", "off"].includes(now)), clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
</script>

<header><span class="face"><Icon name="mic" size={20} /></span><div class="grow"><b>Your voice here</b><small>From the playhead on</small></div>
  <button class="tool" title="Close" aria-label="Close" onclick={() => (ui.recording = false)}><Icon name="close" size={18} /></button></header>
<div class="box">
  {#if error}<p class="bad">{error}</p><button class="wide" onclick={() => open(mic)}>Look again</button>
  {:else}
    <div class="set"><span>Microphone</span><Choose label="Microphone" value={mic} options={[["", "The usual one"], ...mics.filter(d => d.deviceId !== "default").map(d => [d.deviceId, d.label || "Microphone"])]} pick={choose} /></div>
    <div class="level" title="How loud you are"><i bind:this={bar}></i></div>
    <div class="set"><span>The video is</span><Choose label="How loud the video is meanwhile" value={film} options={FILM} pick={v => { film = v; localStorage.setItem("mic-film", v); }} /></div>
    <div class="big" class:live={now === "recording"} aria-live="polite">{#if now === "counting"}{count}{:else if now === "recording"}{clock(said)}{:else if now === "sending"}Keeping it{:else if now === "measuring"}Listening{:else}{clock(said)}{/if}</div>
    {#if now === "counting"}<button class="wide" onclick={halt}>Not now</button>
    {:else if now === "recording"}<button class="wide" title="Stop{hint("play")}" onclick={() => audio.pause()}><Icon name="pause" size={18} />Stop</button>
    {:else}<button class="wide red" disabled={busy || now === "off"} onclick={() => begin(false)}><Icon name="rec" size={18} />Record from the playhead</button>{/if}
    <button class="wide" disabled={busy || last == null} title="From the same place. The new one takes the place of the last" onclick={() => begin(true)}>Say it again</button>
    <div class="set"><span>{known ? "In step with the video" : "Not measured yet"}</span><button class="quiet" disabled={busy} title="Five clicks are played, and heard by the microphone: how late it is, is taken off. Once for each microphone, with the speakers on" onclick={measure}>{known ? "Measure again" : "Measure"}</button></div>
  {/if}
</div>

<style>
  header { display: flex; align-items: center; gap: 12px; padding: 14px 14px 10px; background: none; height: auto; } .grow { min-width: 0; flex: 1; }
  .face { width: 42px; height: 42px; border-radius: 12px; background: var(--raised); display: grid; place-items: center; flex: none; } b { font: 600 17px var(--head); display: block; } small { color: var(--dim); font-size: 14px; }
  .box { flex: 1; min-height: 0; overflow-y: auto; padding: 0 16px 16px; display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 6px; }
  .set { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 36px; } .set :global(.choose) { min-width: 0; overflow: hidden; max-width: 190px; } .set span { white-space: nowrap; }
  .level { height: 6px; border-radius: 3px; background: var(--hover); overflow: hidden; margin: 2px 0 8px; } .level i { display: block; height: 100%; background: linear-gradient(90deg, var(--moss) 70%, var(--marigold) 85%, var(--red)); transform: scaleX(0); transform-origin: left; }
  .big { font: 700 44px/1 var(--head); text-align: center; padding: 16px 0; font-variant-numeric: tabular-nums; height: 76px; color: var(--dim); } .live { color: var(--red); }
  .wide { height: 42px; border-radius: 13px; background: var(--raised); font-weight: 600; display: flex; align-items: center; justify-content: center; gap: 9px; } .wide:hover:not(:disabled) { background: var(--hover); } .wide:disabled { opacity: .5; } .red { background: var(--red); color: var(--on-red); } .red:hover:not(:disabled) { background: var(--red); filter: brightness(1.08); }
  .bad { margin: 4px 0 8px; color: var(--dim); line-height: 1.5; }
</style>
