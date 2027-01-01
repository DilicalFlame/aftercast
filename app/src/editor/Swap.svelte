<script>
  // Choosing a picture or a sound: what fits the words here, the library, or online. The one
  // looked at shows large, in its place in the video, before it is used.
  import { onMount } from "svelte";
  import { app, ui, api, fail, start, clock, toEdit, lineAt, playSpan, audio, seekTo } from "./core.svelte.js";
  import { clipById, alternatives, tryAsset, library, findIn, forgetLibrary, clipUrl, media, nameOf } from "./seq.svelte.js";
  import { lookAtAsset } from "./files.svelte.js";
  import Icon from "../ui/Icon.svelte";
  import Choose from "../ui/Choose.svelte";

  const w = ui.swap, c = w.clip ? clipById(w.clip) : null, sounds = w.sounds;
  const said = (() => { const n = lineAt(c ? c.start + 0.2 : w.at), l = app.P.chunks[n - 1]; return l && !l.noise ? l.t : ""; })();
  let from = $state(sounds || !said ? "library" : "fits"), words = $state(w.first), list = $state.raw(null), on = $state.raw(null), total = $state(0), sources = $state.raw([]), source = $state("");
  const key = a => a.item?.id ?? a.id;
  let turn = 0, timer;
  async function look() {
    const me = ++turn, got = l => { if (me === turn) list = l; }; list = null;
    try {
      if (from === "online") {
        if (!words.trim()) return got([]);
        got((await api(`api/assets/online?source=${source}&q=${encodeURIComponent(words.trim())}&page=1`)).items);
      } else if (from === "fits" && !words.trim() && c) got(await alternatives(c, said, l => l.length && got(l)));
      else got(await findIn(words.trim() || (from === "fits" ? said : ""), sounds));
      if (me === turn && from === "fits" && !words.trim() && !list?.length) got(await findIn("", sounds)); // no search by meaning yet: all there is
    } catch (e) { fail(e); got([]); }
  }
  onMount(() => {
    library().then(l => { total = [...l.values()].filter(a => (a.kind === "audio") === sounds).length; }, () => {});
    api("api/assets/sources").then(g => { sources = g.sources; source = (sources.find(s => sounds === /sound|audio|music/i.test(s.id + (s.kind ?? ""))) ?? sources[0])?.id ?? ""; }, () => {});
    look(); return () => tryAsset(null, null);
  });
  const typed = () => { clearTimeout(timer); if (from !== "online") timer = setTimeout(look, sounds ? 150 : 450); };
  function see(a) { on = a; if (a.item) return; if (c) tryAsset(c, a); else if (sounds) { player?.pause(); player = new Audio("asset/file/" + a.id); player.play().catch(() => {}); } }
  let player;
  function close() { player?.pause(); tryAsset(null, null); ui.swap = null; }
  let bringing = $state(false);
  async function use() {
    let a = on; if (!a) return;
    if (a.item) { // from online: brought into the library first
      bringing = true;
      const old = new Set((await library()).keys());
      await start("api/assets/download", { source, items: [{ branch: app.Q.branches?.[0] ?? "favorites", item: a.item }] });
      while (app.job?.running) await new Promise(r => setTimeout(r, 300));
      forgetLibrary(); a = [...(await library()).values()].filter(x => !old.has(x.id)).at(-1); bringing = false;
      if (!a) return fail(new Error("It could not be brought in."));
    }
    close(); w.done(a);
  }
  let end = $derived(c ? c.end : Math.min(app.P.duration, w.at + 4)), begin = c ? c.start : w.at;
  const face = a => (a.item ? a.item.thumb ?? a.item.preview ?? "" : `asset/thumb/${a.id}`);
  const name = a => (a.item ?? a).title || (a.item ?? a).caption || "Untitled";
  const old = c && !sounds && (c.asset && media(c)?.thumb ? `asset/thumb/${c.asset}` : media(c)?.kind === "image" ? clipUrl(c) : "");
  function keys(e) { if (e.key === "Escape") { e.stopPropagation(); close(); } }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="swap" aria-label={sounds ? "Choose a sound" : "Choose a picture"} onkeydown={keys}>
  <div class="find">
    <h1>{sounds ? "What should people hear here?" : "What should people see here?"}</h1>
    <p class="line say">{said}</p>
    <div class="row">
      <!-- svelte-ignore a11y_autofocus -->
      <label class="seek"><Icon name="search" size={20} /><input type="text" autofocus placeholder={sounds ? "Rain, whoosh, piano" : "Describe it, or name a feeling"} aria-label="Describe it" bind:value={words} oninput={typed} onkeydown={e => { if (e.key === "Enter") look(); }}></label>
      <div class="chips">{#each [...(sounds || !said ? [] : [["fits", "Fits the words"]]), ["library", "Library"], ["online", "Online"]] as [v, t]}<button aria-pressed={from === v} onclick={() => { from = v; on = null; look(); }}>{t}{#if v === "library" && total}<small>{total.toLocaleString()}</small>{/if}</button>{/each}</div>
    </div>
    {#if from === "online" && sources.length}<div class="from">From <Choose value={source} label="Where from" options={sources.map(s => [s.id, s.name ?? s.id])} pick={v => { source = v; look(); }} /></div>{/if}
    <div class="grid" class:sounds>
      {#each list ?? [] as a (key(a))}
        <button class:on={on && key(on) === key(a)} title={name(a)} onclick={() => see(a)} ondblclick={() => { see(a); use(); }}>
          {#if sounds}<Icon name="play" size={18} /><span class="grow">{name(a)}</span><small>{(a.item ?? a).len ? (a.item ?? a).len.toFixed(1) + " s" : ""}</small>
          {:else}<img loading="lazy" src={face(a)} alt={name(a)}>{#if a.kind === "video" || a.item?.kind === "video"}<i><Icon name="film" size={14} />{a.len ? clock(a.len, 0) : ""}</i>{/if}{#if on && key(on) === key(a)}<b><Icon name="check" size={18} /></b>{/if}{/if}
        </button>
      {:else}<p class="none">{list === null ? "Looking" : from === "online" && !words.trim() ? "Say what to look for, then Enter." : from !== "online" && !total ? "Your library is empty. Look online, or bring a file in under Add, Files." : "Nothing found. Try other words."}</p>{/each}
    </div>
  </div>
  <div class="view">
    {#if !sounds}
      <div class="big">{#if on}{#if !on.item && on.kind === "video"}<!-- svelte-ignore a11y_media_has_caption --><video src="asset/file/{on.id}" autoplay muted loop></video>{:else}<img src={face(on)} alt="">{/if}{:else if old}<img src={old} alt="">{/if}
        {#if said}<p class="say">{said}</p>{/if}</div>
    {/if}
    <div class="about">
      {#if on && old}<img src={old} alt="The one that is there now">{/if}
      <div><small>{clock(toEdit(begin), 0)} to {clock(toEdit(end), 0)}</small><h2>{on ? name(on) : c ? nameOf(c) : "Nothing chosen yet"}</h2>
        <button class="quiet" onclick={() => (audio.paused ? playSpan(begin, end, { loop: true }) : (audio.pause(), seekTo(begin)))}><Icon name="play" size={16} />Hear your voice here</button></div>
    </div>
    <div class="row"><button class="btn next bare" disabled={!on || bringing} onclick={use}>{bringing ? "Bringing it in" : sounds ? "Use this sound" : "Use this picture"}</button>{#if on && !on.item && ["video", "audio"].includes(on.kind) && !c}<button class="btn bare" title="Look at it with an in and an out, then put that part in" onclick={() => { const id = on.id; close(); lookAtAsset(id); }}>Use a part</button>{/if}<button class="btn bare" onclick={close}>{c ? "Keep the old one" : "Cancel"}</button></div>
  </div>
</section>

<style>
  .swap { position: absolute; inset: 0; z-index: 10; background: var(--page); display: grid; grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr); gap: 28px; padding: 16px 20px 0 32px; }
  .find { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  h1 { font: 800 32px/1.2 var(--head); margin: 0; } .line { color: var(--marigold-text); font-size: 18px; margin: 2px 0 14px; min-height: 1em; }
  .row { display: flex; align-items: center; gap: 14px; } .seek { flex: 1; min-width: 0; height: 48px; display: flex; align-items: center; gap: 12px; padding: 0 18px; border-radius: 16px; background: var(--raised); } .seek:focus-within { outline: 2px solid var(--marigold); } .chips { flex-wrap: nowrap; } .from { color: var(--dim); padding: 8px 4px 0; }
  .seek input { flex: 1; min-width: 0; height: 100%; border: 0; font-size: 16px; padding: 0; background: none; outline: none; }
  .grid { flex: 1; min-height: 0; overflow-y: auto; margin: 14px -4px 0; padding: 4px 4px 16px; display: grid; grid-template-columns: repeat(3, 1fr); gap: 9px; align-content: start; }
  .grid button { position: relative; aspect-ratio: 300/144; border-radius: 18px; overflow: hidden; background: var(--panel); } .grid img { width: 100%; height: 100%; object-fit: cover; display: block; } .grid button:hover { box-shadow: 0 0 0 2px var(--dim); } .grid .on { box-shadow: 0 0 0 4px var(--marigold) !important; }
  .grid b { position: absolute; right: 10px; top: 10px; width: 32px; height: 32px; border-radius: 50%; background: var(--marigold); color: var(--on-marigold); display: grid; place-items: center; }
  .grid i { position: absolute; left: 10px; bottom: 9px; display: flex; gap: 5px; align-items: center; padding: 2px 8px; border-radius: 8px; background: #101011cc; color: #f6f5f2; font: 500 13px var(--ui); }
  .sounds { grid-template-columns: 1fr 1fr; } .sounds button { aspect-ratio: auto; height: 52px; display: flex; align-items: center; gap: 12px; padding: 0 16px; text-align: left; font-weight: 500; } .sounds span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); }
  .grid .none { grid-column: 1 / -1; }
  .view { min-width: 0; min-height: 0; padding-bottom: 12px; display: flex; flex-direction: column; gap: 14px; } .big { position: relative; aspect-ratio: 16/9; border-radius: 22px; overflow: hidden; background: var(--panel); min-height: 0; flex: 0 1 auto; } .big img, .big video { width: 100%; height: 100%; object-fit: cover; }
  .big p { position: absolute; left: 5%; right: 5%; bottom: 6%; margin: 0; text-align: center; color: #fff; font-size: 24px; font-weight: 600; text-shadow: 0 0 4px #000, 0 2px 2px #000; }
  .about { display: flex; gap: 16px; align-items: flex-start; } .about img { width: 150px; aspect-ratio: 16/9; object-fit: cover; border-radius: 16px; } h2 { font: 700 21px var(--head); margin: 1px 0; } .about .quiet { margin-left: -10px; } .view .row { gap: 4px; flex: none; } .about { flex: none; }
</style>
