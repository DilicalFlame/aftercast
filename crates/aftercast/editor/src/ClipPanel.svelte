<script>
  // The clip in hand: what it plays, where it sits, how it comes in and moves, its level.
  import { app, clock, toEdit, seekTo } from "./core.svelte.js";
  import { tlx, clipById, trackOf, media, scenesTrack, change, removeClip, split, duplicate, pick, replaceAsset, MOVES } from "./seq.svelte.js";
  import Num from "./Num.svelte";

  let c = $derived(tlx.clip ? clipById(tlx.clip) : null);
  let t = $derived(c && trackOf(c)), m = $derived(c && media(c));
  let video = $derived(t?.kind === "video"), scene = $derived(t?.id === scenesTrack());
  const set = (k, v) => change(c.id, x => { if (v === undefined || v === null || v === "") delete x[k]; else x[k] = v; });
  let into = $derived((c?.into ?? "cut").split(/\s+/));
</script>

<div id="clippanel" class="clipp">
  {#if !c}
    <p class="empty">Click a clip on the timeline.</p>
  {:else}
    <div class="cphead">
      {#if video && c.asset && m?.thumb}<img src="/asset/thumb/{c.asset}" alt="" />{/if}
      <div class="grow">
        <b>{c.label || m?.name || c.id}</b>
        <small class="mono">{t.name} · {clock(toEdit(c.start))} to {clock(toEdit(c.end))} · {(toEdit(c.end) - toEdit(c.start)).toFixed(1)} s{c.asset ? " · a" + c.asset : ""}</small>
        {#if m && !m.found}<small class="bad">Its file is not found.</small>{/if}
      </div>
    </div>
    <div class="cprow">
      <button class="btn small" onclick={e => pick(e, !video, a => replaceAsset(c.id, a))}>Replace</button>
      <button class="btn small" title="Play from its start" onclick={() => seekTo(c.start)}>Go to</button>
      <button class="btn small" title="Split at the playhead (B)" onclick={() => split(c.id)}>Split</button>
      <button class="btn small" onclick={() => duplicate(c.id)}>Duplicate</button>
      <span class="grow"></span>
      <button class="btn small" title="Delete (Del)" onclick={() => removeClip(c.id)}>Delete</button>
    </div>
    {#if scene}
      <label class="cpf"><span>In</span>
        <select value={into[0]} onchange={e => set("into", e.target.value === "cut" ? null : e.target.value + (into[1] ? " " + into[1] : ""))}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
        {#if into[0] !== "cut" && into[0] !== "match"}<Num value={+(into[1] || 0)} min={0} max={3} step={0.05} unit="s" title="Its length; 0: the usual one" onchange={v => set("into", into[0] + (v ? " " + v : ""))} />{/if}
      </label>
    {:else if video}
      <label class="cpf"><span>Out</span>
        <select value={c.out ?? "cut"} onchange={e => set("out", e.target.value === "cut" ? null : e.target.value)}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
      </label>
    {/if}
    {#if video}
      <div class="cpf"><span>Move</span>
        <div class="seg">{#each MOVES as mv}<button aria-pressed={(c.move ?? "none") === mv} onclick={() => set("move", mv === "none" ? null : mv)}>{mv}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Fit</span>
        <div class="seg"><button aria-pressed={c.fit !== "contain"} onclick={() => set("fit", null)}>Fill</button><button aria-pressed={c.fit === "contain"} onclick={() => set("fit", "contain")}>Whole</button></div>
      </div>
      {#if !scene}
        <div class="cpf"><span>Place</span>
          {#each ["x", "y", "w", "h"] as k, i}
            <Num value={+(((c.place ?? [0, 0, 1, 1])[i]) * 100).toFixed(1)} min={0} max={100} step={0.5} unit="%" label={k} onchange={v => { const p = [...(c.place ?? [0, 0, 1, 1])]; p[i] = v / 100; set("place", p); }} />
          {/each}
        </div>
        <div class="cpf"><span>Opacity</span><Num value={Math.round((c.opacity ?? 1) * 100)} min={0} max={100} step={1} unit="%" onchange={v => set("opacity", v === 100 ? null : v / 100)} /></div>
      {/if}
    {:else}
      <div class="cpf"><span>Level</span><Num value={Math.round((c.gain ?? 1) * 100)} min={0} max={200} step={1} unit="%" onchange={v => set("gain", v === 100 ? null : v / 100)} /></div>
      <div class="cpf"><span></span>
        <label class="chk"><input type="checkbox" checked={!!c.duck} onchange={e => set("duck", e.target.checked || null)} /> Duck under the voice</label>
        <label class="chk"><input type="checkbox" checked={!!c.loop} onchange={e => set("loop", e.target.checked || null)} /> Loop</label>
      </div>
    {/if}
    {#if !scene}
      <div class="cpf"><span>Fades</span>
        <Num value={c.fade_in ?? 0} min={0} max={5} step={0.05} unit="s" label="in" onchange={v => set("fade_in", v || null)} />
        <Num value={c.fade_out ?? 0} min={0} max={5} step={0.05} unit="s" label="out" onchange={v => set("fade_out", v || null)} />
      </div>
    {/if}
    {#if m?.kind === "video" || m?.kind === "audio"}
      <div class="cpf"><span>From</span><Num value={c.from ?? 0} min={0} step={0.1} unit="s" title="Seconds into its file where it starts" onchange={v => set("from", v || null)} /></div>
    {/if}
    <label class="cpf"><span>Name</span><input type="text" value={c.label ?? ""} onchange={e => set("label", e.target.value.trim() || null)} /></label>
  {/if}
</div>
