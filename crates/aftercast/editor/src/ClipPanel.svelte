<script>
  // The clip in hand: what it plays, where it sits, how it comes in and moves, its level.
  import { app, clock, toEdit, seekTo } from "./core.svelte.js";
  import { tlx, clipById, trackOf, media, scenesTrack, change, removeClip, split, duplicate, pick, replaceAsset, MOVES, picked, keyed, into, setKeyed, toggleKey, dB, gainOf, alternatives } from "./seq.svelte.js";
  import { audio } from "./core.svelte.js";
  import Num from "./Num.svelte";

  let c = $derived(tlx.clip ? clipById(tlx.clip) : null);
  let t = $derived(c && trackOf(c)), m = $derived(c && media(c));
  let video = $derived(t?.kind === "video"), scene = $derived(t?.id === scenesTrack());
  const set = (k, v) => change(c.id, x => { if (v === undefined || v === null || v === "") delete x[k]; else x[k] = v; });
  // What could replace it, looked for when another clip is taken in hand.
  let alts = $state(null), altFor = null;
  $effect(() => { const x = c; if (!x || x.text || x.id + x.asset === altFor) return; altFor = x.id + x.asset; alts = null; alternatives(x).then(l => { if (altFor === x.id + x.asset) alts = l; }).catch(() => (alts = [])); });
  let tin = $derived((c?.into ?? "cut").split(/\s+/));
  let n = $derived(picked().length);
  // The playhead, followed: the values of an animated clip are those at it.
  let now = $state(0);
  $effect(() => { let id; const f = () => { id = requestAnimationFrame(f); if (Math.abs(audio.currentTime - now) > 0.01) now = audio.currentTime; }; f(); return () => cancelAnimationFrame(id); });
  let k = $derived.by(() => { now; return c ? keyed(c, into(c)) : null; });
  let onKey = $derived.by(() => { now; return !!c?.keys?.some(y => Math.abs(y.at - into(c)) < 0.05); });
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
      {#if !c.text}<button class="btn small" onclick={e => pick(e, !video, a => replaceAsset(c.id, a))}>Replace</button>{/if}
      <button class="btn small" title="Play from its start" onclick={() => seekTo(c.start)}>Go to</button>
      <button class="btn small" title="Split at the playhead (B)" onclick={() => split(c.id)}>Split</button>
      <button class="btn small" onclick={() => duplicate(c.id)}>Duplicate</button>
      <span class="grow"></span>
      <button class="btn small" title="Delete (Del); Shift Del closes the gap" onclick={e => removeClip(picked(), e.shiftKey)}>{n > 1 ? `Delete ${n}` : "Delete"}</button>
    </div>
    {#if c.text !== undefined && c.text !== null && c.text !== ""}
      <label class="cpf"><span>Words</span><textarea rows="2" value={c.text} onchange={e => set("text", e.target.value.trim() || "Title")}></textarea></label>
    {/if}
    {#if scene}
      <label class="cpf"><span>In</span>
        <select value={tin[0]} onchange={e => set("into", e.target.value === "cut" ? null : e.target.value + (tin[1] ? " " + tin[1] : ""))}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
        {#if tin[0] !== "cut" && tin[0] !== "match"}<Num value={+(tin[1] || 0)} min={0} max={3} step={0.05} unit="s" title="Its length; 0: the usual one" onchange={v => set("into", tin[0] + (v ? " " + v : ""))} />{/if}
      </label>
    {:else if video}
      <label class="cpf"><span>Out</span>
        <select value={c.out ?? "cut"} onchange={e => set("out", e.target.value === "cut" ? null : e.target.value)}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
      </label>
    {/if}
    {#if video && !c.text}
      <div class="cpf"><span>Move</span>
        <div class="seg">{#each MOVES as mv}<button aria-pressed={(c.move ?? "none") === mv} onclick={() => set("move", mv === "none" ? null : mv)}>{mv}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Fit</span>
        <div class="seg"><button aria-pressed={c.fit !== "contain"} onclick={() => set("fit", null)}>Fill</button><button aria-pressed={c.fit === "contain"} onclick={() => set("fit", "contain")}>Whole</button></div>
      </div>
    {/if}
    {#if video}
      {#if !scene}
        <div class="cpf"><span>Place</span>
          <Num value={+(k.x * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" label="x" onchange={v => setKeyed(c, "x", v / 100)} />
          <Num value={+(k.y * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" label="y" onchange={v => setKeyed(c, "y", v / 100)} />
          {#each ["w", "h"] as key, j}
            <Num value={+(((c.place ?? [0, 0, 1, 0])[j + 2]) * 100).toFixed(1)} min={0} max={100} step={0.5} unit="%" label={key} onchange={v => { const p = [...(c.place ?? [0, 0, 1, 0])]; p[j + 2] = v / 100; set("place", p); }} />
          {/each}
        </div>
        <div class="cpf"><span>Opacity</span><Num value={Math.round(k.opacity * 100)} min={0} max={100} step={1} unit="%" onchange={v => setKeyed(c, "opacity", v / 100)} /></div>
        <div class="cpf"><span>Keys</span>
          <button class="btn small" aria-pressed={onKey} title="A keyframe at the playhead (G): with keys, x, y and opacity change from one to the next" onclick={() => toggleKey(c)}>{onKey ? "◆ Remove key" : "◇ Add key"}</button>
          {#if c.keys?.length}<small class="mono">{c.keys.length} {c.keys.length === 1 ? "key" : "keys"}</small><button class="tx" onclick={() => set("keys", null)}>Clear</button>{/if}
        </div>
      {/if}
    {:else}
      <div class="cpf"><span>Volume</span><Num value={dB(c.gain ?? 1)} min={-40} max={12} step={0.5} unit="dB" title="Against the voice: 0 as the file is; drag or type" onchange={d => set("gain", gainOf(d) === 1 ? null : gainOf(d))} />
        <div class="seg">{#each [["Quiet", -14], ["Under", -8], ["Even", 0], ["Loud", 4]] as [n, d]}<button aria-pressed={Math.abs(dB(c.gain ?? 1) - d) < 0.3} title="{d} dB" onclick={() => set("gain", d ? gainOf(d) : null)}>{n}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Pan</span><Num value={Math.round((c.pan ?? 0) * 100)} min={-100} max={100} step={5} unit="" title="-100 left, 0 the middle, 100 right" onchange={v => set("pan", v ? v / 100 : null)} /></div>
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
    {#if !c.text}
      <div class="cpf alts"><span>Others</span>
        {#if alts === null}<small class="mono">looking…</small>
        {:else if !alts.length}<small class="mono">none found</small>
        {:else}
          <div class="altlist" class:snd={!video}>
            {#each alts as a (a.id)}
              <button title="Use this: {a.caption || a.title || "a" + a.id}" onclick={() => replaceAsset(c.id, a)}>
                {#if video}<img loading="lazy" src="/asset/thumb/{a.id}" alt="" />{:else}{(a.title || a.caption || "a" + a.id).slice(0, 40)}{/if}
              </button>
            {/each}
          </div>
        {/if}
        <button class="tx" onclick={e => pick(e, !video, a => replaceAsset(c.id, a), c.label || "")}>Search…</button>
      </div>
    {/if}
    <label class="cpf"><span>Name</span><input type="text" value={c.label ?? ""} onchange={e => set("label", e.target.value.trim() || null)} /></label>
  {/if}
</div>
