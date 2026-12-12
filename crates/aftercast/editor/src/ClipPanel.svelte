<script>
  // The inspector, under the monitor: the clip in hand. Settings: what it plays, where it sits,
  // how it comes in and moves, its level. Replace: others that could take its place, found at
  // once, each tried in the monitor (or heard) before it is kept.
  import { app, toast, clock, toEdit, seekTo } from "./core.svelte.js";
  import { tlx, clipById, trackOf, media, scenesTrack, change, removeClip, split, duplicate, pick, replaceAsset, MOVES, picked, keyed, into, setKeyed, toggleKey, align, spread, order, dB, gainOf, alternatives, tryAsset, keepTry, live, group, setCrop, trySeq } from "./seq.svelte.js";
  import { audio } from "./core.svelte.js";
  import Num from "./Num.svelte";
  import { saveFavorite, restyle, fonts, loadFonts, merge, canMerge, redraw, restyled } from "./elements.svelte.js";
  import { onMount } from "svelte";
  onMount(() => { loadFonts().catch(() => {}); });

  let c = $derived(tlx.clip ? clipById(tlx.clip) : null);
  let t = $derived(c && trackOf(c)), m = $derived(c && media(c));
  let video = $derived(t?.kind === "video"), scene = $derived(t?.id === scenesTrack());
  const set = (k, v, how) => change(c.id, x => { if (v === undefined || v === null || v === "") delete x[k]; else x[k] = v; }, how);
  let tab = $state("set"); // set or swap
  // What could replace it: looked for when Replace opens, again for words typed.
  let alts = $state(null), altFor = "", words = $state(""), timer;
  function look(x, w = "") { const key = x.id + ":" + x.asset + ":" + w; if (key === altFor) return; altFor = key; alts = null; alternatives(x, w, l => { if (altFor === key && l.length) alts = l; }).then(l => { if (altFor === key) alts = l; }, () => (alts = alts ?? [])); }
  $effect(() => { const x = c; if (x && !x.text && tab === "swap") look(x, words); });
  $effect(() => { c?.id; tab; return () => tryAsset(null, null); }); // a try ends with the clip or the tab
  const typed = e => { clearTimeout(timer); const v = e.target.value; timer = setTimeout(() => (words = v), 400); };
  let trying = $derived(tlx.try && tlx.try.id === c?.id ? tlx.try.asset : null);
  let tin = $derived((c?.into ?? "cut").split(/\s+/));
  let n = $derived(picked().length);
  // The playhead, followed: the values of an animated clip are those at it.
  let now = $state(0);
  $effect(() => { let id; const f = () => { id = requestAnimationFrame(f); if (Math.abs(audio.currentTime - now) > 0.01) now = audio.currentTime; }; f(); return () => cancelAnimationFrame(id); });
  let k = $derived.by(() => { now; return c ? keyed(c, into(c)) : null; });
  let onKey = $derived.by(() => { now; return !!c?.keys?.some(y => Math.abs(y.at - into(c)) < 0.05); });
  // The tilt, in degrees back and aside; flat is not kept.
  let tilt = $derived(c?.tilt ?? [0, 0]);
  const flat = t => (t[0] || t[1] ? t : null);
  function turn3d(e, c) {
    const pad = e.currentTarget, x0 = e.clientX, y0 = e.clientY, from = tilt;
    const deg = v => Math.round(Math.max(-60, Math.min(60, v)));
    let to = null;
    const move = ev => { to = [deg(from[0] - ev.clientY + y0), deg(from[1] + ev.clientX - x0)]; set("tilt", flat(to), trySeq); };
    pad.setPointerCapture(e.pointerId);
    pad.addEventListener("pointermove", move);
    pad.addEventListener("pointerup", () => { pad.removeEventListener("pointermove", move); if (to) set("tilt", flat(to)); }, { once: true });
  }
  const leaf = shapes => (shapes[0]?.type === "group" ? leaf(shapes[0].shapes) : shapes[0] ?? {});
</script>

{#snippet fills(now, to)}
  <div class="cpf"><span>Fill</span>
    <input type="color" aria-label="Fill" value={now.color} onchange={e => to.color(e.target.value)} />
    <label class="chk"><input type="checkbox" checked={!!now.color2} onchange={e => to.color2(e.target.checked ? "#8b5cf6" : "")} /> Gradient</label>
    {#if now.color2}<input type="color" aria-label="Gradient's other colour" value={now.color2} onchange={e => to.color2(e.target.value)} />
      <Num value={now.angle} min={0} max={360} step={15} unit="°" label="angle" onchange={to.angle} />{/if}
  </div>
  <div class="cpf"><span>Outline</span>
    <label class="chk"><input type="checkbox" checked={!!now.outline} onchange={e => to.outline(e.target.checked ? "#000000" : "")} /> On</label>
    {#if now.outline}<input type="color" aria-label="Outline colour" value={now.outline.slice(0, 7)} onchange={e => to.outline(e.target.value)} />
      <Num value={now.width} min={1} max={60} step={1} unit="px" onchange={to.width} />{/if}
  </div>
{/snippet}

<div id="clippanel" class="clipp">
  {#if !c}
    <p class="empty">Click a clip on the timeline to set it here, or to replace it with another.<br />Right click an empty track to add one.</p>
  {:else}
    <div class="cphead">
      {#if video && c.asset && m?.thumb}<img src="/asset/thumb/{c.asset}" alt="" />{/if}
      <div class="grow">
        <b>{c.label || m?.name || c.id}</b>
        <small class="mono">{t.name} · {clock(toEdit(c.start))} to {clock(toEdit(c.end))} · {(toEdit(c.end) - toEdit(c.start)).toFixed(1)} s{c.asset ? " · a" + c.asset : ""}</small>
        {#if m && !m.found}<small class="bad">Its file is not found.</small>{/if}
      </div>
    </div>
    <div class="seg itabs" role="tablist">
      <button role="tab" aria-selected={tab === "set"} onclick={() => (tab = "set")}>Settings</button>
      {#if !c.text && !c.style}<button role="tab" aria-selected={tab === "swap"} onclick={() => (tab = "swap")}>Replace</button>{/if}
    </div>
    {#if tab === "swap" && !c.text && !c.style}
      <div class="swap">
        <input type="search" placeholder={video ? "Other words: what should be in the picture" : "Other words: rain, whoosh, piano"} value={words} oninput={typed} />
        {#if trying}
          <div class="trying">
            <span class="grow">Trying <b>{(trying.caption || trying.title || "a" + trying.id).slice(0, 60)}</b>{video ? " in the monitor" : ""}</span>
            <button class="btn small primary" onclick={keepTry}>Use this</button>
            <button class="btn small" onclick={() => tryAsset(null, null)}>Back</button>
          </div>
        {/if}
        {#if alts === null}<p class="empty">Looking…</p>
        {:else if !alts.length}<p class="empty">Nothing found. Try other words.</p>
        {:else}
          <div class="grid" class:snd={!video}>
            {#each alts as a (a.id)}
              <button class:on={trying?.id === a.id} title="{a.caption || a.title || 'a' + a.id}{a.len ? ' · ' + a.len.toFixed(1) + ' s' : ''} (click to try it, double click to use it)"
                onclick={() => tryAsset(c, a)} ondblclick={() => { tryAsset(c, a); keepTry(); }}>
                {#if video}<img loading="lazy" src="/asset/thumb/{a.id}" alt="" />{#if a.kind !== "image"}<small>{a.kind}{a.len ? " " + a.len.toFixed(0) + "s" : ""}</small>{/if}
                {:else}<span class="pl">▶</span><span class="grow">{(a.title || a.caption || "a" + a.id).slice(0, 60)}</span><small>{a.len ? a.len.toFixed(1) + " s" : ""}</small>{/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
    {#if c.text || c.style}
    <details class="sec" open><summary>Content</summary>
    {#if c.style?.kind === "draw"}
      {@const first = leaf(c.style.drawing.shapes)}
      {@const paintAll = patch => redraw(c.id, { ...c.style.drawing, shapes: restyled(c.style.drawing.shapes, patch) })}
      {@render fills({ color: (first.fill || "#ffffff").slice(0, 7), color2: first.gradient?.[1], angle: first.angle ?? 0, outline: first.outline, width: first.outline_width ?? 8 }, {
        color: v => paintAll(first.gradient ? { gradient: [v, first.gradient[1]] } : { fill: v }),
        color2: v => paintAll(v ? { gradient: [first.gradient?.[0] ?? first.fill ?? "#ffffff", v] } : { gradient: undefined, fill: first.gradient?.[0] ?? first.fill }),
        angle: v => paintAll({ angle: v }),
        outline: v => paintAll({ outline: v || undefined, outline_width: v ? first.outline_width ?? 8 : undefined }),
        width: v => paintAll({ outline_width: v }),
      })}
      <details class="cpf code"><summary>Drawing code</summary>
        <textarea rows="10" spellcheck="false" value={JSON.stringify(c.style.drawing, null, 1)} onchange={e => { try { redraw(c.id, JSON.parse(e.target.value)); } catch (x) { toast("Not a drawing: " + x.message, true); } }}></textarea>
      </details>
    {:else if c.text}
      {@const s = c.style ?? { font: "", size: 96, weight: 700, color: "#ffffff", back: "", outline: "", shadow: true }}
      <label class="cpf"><span>Words</span><textarea rows="2" value={c.text} onchange={e => { const words = e.target.value.trim() || "Title"; c.style ? restyle(c.id, {}, words) : set("text", words); }}></textarea></label>
      <details class="cpf faces"><summary title="Typeface"><span>Font</span><b style:font-family="'{s.font}'">{s.font || "as it is"}</b></summary>
        <div>{#each fonts.families as f}<button style:font-family="'{f}'" aria-pressed={s.font === f} onclick={e => { e.target.closest("details").open = false; restyle(c.id, { font: f }); }}>{f}</button>{:else}<p class="empty">No fonts yet: install them under Text.</p>{/each}</div>
      </details>
      <div class="cpf"><span>Size</span>
        <Num value={s.size} min={12} max={400} step={2} unit="" onchange={v => restyle(c.id, { size: v })} />
        <button class="btn small" aria-pressed={s.weight >= 700} title="Bold" onclick={() => restyle(c.id, { weight: s.weight >= 700 ? 400 : 700 })}><b>B</b></button>
        <div class="seg">{#each ["left", "center", "right"] as a}<button aria-pressed={(s.align ?? "center") === a} onclick={() => restyle(c.id, { align: a })}>{a}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Colour</span>
        <input type="color" title="The letters" value={s.color} onchange={e => restyle(c.id, { color: e.target.value })} />
        {#each [["back", "Box", "#000000"], ["outline", "Outline", "#000000"]] as [key, name, first]}
          <label class="chk"><input type="checkbox" checked={!!s[key]} onchange={e => restyle(c.id, { [key]: e.target.checked ? first : "" })} /> {name}</label>
          {#if s[key]}<input type="color" aria-label={name} value={s[key]} onchange={e => restyle(c.id, { [key]: e.target.value })} />{/if}
        {/each}
        <label class="chk"><input type="checkbox" checked={s.shadow} onchange={e => restyle(c.id, { shadow: e.target.checked })} /> Shadow</label>
      </div>
    {:else if c.style}
      {@const s = c.style}
      {#if s.kind === "shape"}
        {@render fills({ color: s.color, color2: s.color2, angle: s.angle ?? 0, outline: s.outline, width: s.outlineWidth ?? 8 }, {
          color: v => restyle(c.id, { color: v }), color2: v => restyle(c.id, { color2: v }), angle: v => restyle(c.id, { angle: v }),
          outline: v => restyle(c.id, { outline: v }), width: v => restyle(c.id, { outlineWidth: v }),
        })}
      {:else}
        <div class="cpf"><span>Colour</span><input type="color" value={s.color} onchange={e => restyle(c.id, { color: e.target.value })} /></div>
      {/if}
    {/if}
    </details>
    {/if}
    {#if video}
    <details class="sec" open={!!c.tilt}><summary>3D tilt</summary>
      <div class="tilt">
        <button class="pad" title="Drag to tilt it in space; double click to set it flat" aria-label="Tilt: {tilt[0]} degrees back, {tilt[1]} degrees aside" onpointerdown={e => turn3d(e, c)} ondblclick={() => set("tilt", null)}>
          <i style:transform="perspective(160px) rotateX({tilt[0]}deg) rotateY({tilt[1]}deg)">Aa</i>
        </button>
        <div>
          {#each ["back", "aside"] as label, n}
            <Num value={tilt[n]} min={-60} max={60} step={1} unit="°" {label} {...live((v, how) => set("tilt", flat(tilt.with(n, v)), how))} />
          {/each}
        </div>
      </div>
    </details>
    {/if}
    {#if video}
    <details class="sec" open><summary>Transform</summary>
    {#if video}
      <div class="cpf"><span>Place</span>
        <Num value={+(k.x * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" label="x" {...live((v, how) => setKeyed(c, "x", v / 100, how))} />
        <Num value={+(k.y * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" label="y" {...live((v, how) => setKeyed(c, "y", v / 100, how))} />
        {#each ["w", "h"] as key, j}
          <Num value={+(((c.place ?? [0, 0, 1, scene ? 1 : 0])[j + 2]) * 100).toFixed(1)} min={0} max={400} step={0.5} unit="%" label={key} {...live((v, how) => { const p = [...(c.place ?? [0, 0, 1, scene ? 1 : 0])]; p[j + 2] = v / 100; set("place", p, how); })} />
        {/each}
      </div>
      <div class="cpf"><span>Turn</span><Num value={c.rotate ?? 0} min={-180} max={180} step={1} unit="°" title="Or drag the round handle on the picture" {...live((v, how) => set("rotate", v || null, how))} />
        <button class="tx" disabled={!c.place && !c.rotate && !c.keys?.length} title="Back to the whole frame, unturned" onclick={() => change(c.id, x => { delete x.place; delete x.rotate; delete x.keys; })}>Reset</button>
      </div>
    {/if}
    {#if video}
      <div class="cpf"><span>Flip</span>
        <button class="btn small" aria-pressed={!!c.flip_x} onclick={() => set("flip_x", !c.flip_x || null)}>Across</button>
        <button class="btn small" aria-pressed={!!c.flip_y} onclick={() => set("flip_y", !c.flip_y || null)}>Down</button>
      </div>
      <div class="cpf"><span title="What is cut away from each side">Crop</span>
        {#each [["left", c.crop?.[0] ?? 0], ["right", c.crop ? 1 - c.crop[0] - c.crop[2] : 0], ["top", c.crop?.[1] ?? 0], ["bottom", c.crop ? 1 - c.crop[1] - c.crop[3] : 0]] as [side, v]}
          <Num value={Math.round(v * 100)} min={0} max={90} step={1} unit="%" label={side} {...live((x, how) => setCrop(c.id, { [side]: x / 100 }, how))} />
        {/each}
      </div>
    {/if}
    </details>
    {/if}
    {#if video || n > 1}
    <details class="sec"><summary>Arrange</summary>
    {#if n > 1 && picked().filter(id => clipById(id) && canMerge(clipById(id))).length > 1}
      <div class="cpf"><span title="The shapes in hand become one; the lowest is the one the others work on">Merge</span>
        <div class="seg">{#each [["union", "Union"], ["subtract", "Subtract"], ["intersect", "Intersect"], ["exclude", "Exclude"]] as [op, name]}<button onclick={() => merge(op)}>{name}</button>{/each}</div>
      </div>
    {/if}
    {#if n > 1}
      <div class="cpf"><span title="A group is picked and moved as one (Ctrl G, Ctrl Shift G)">Group</span><button class="btn small" onclick={() => group(true)}>Group</button><button class="btn small" disabled={!c.group} onclick={() => group(false)}>Ungroup</button></div>
    {/if}
    {#if video}
      <div class="cpf"><span title="One picture lines up with the frame; several (Shift click) with each other">Align</span>
        <div class="seg">{#each [["⇤", "Left", 0, 0], ["↔", "Centre", 0, 0.5], ["⇥", "Right", 0, 1], ["⤒", "Top", 1, 0], ["↕", "Middle", 1, 0.5], ["⤓", "Bottom", 1, 1]] as [g, name, axis, at]}<button title={name} aria-label={name} onclick={() => align(axis, at)}>{g}</button>{/each}</div>
      </div>
      {#if n > 2}<div class="cpf"><span>Space</span><button class="btn small" onclick={() => spread(0)}>Evenly across</button><button class="btn small" onclick={() => spread(1)}>Evenly down</button></div>{/if}
      <div class="cpf"><span>Layer</span><button class="btn small" title="In front of what it overlaps" onclick={() => order(true)}>To front</button><button class="btn small" title="Behind what it overlaps" onclick={() => order(false)}>To back</button></div>
    {/if}
    </details>
    {/if}
    {#if video}
    <details class="sec" open><summary>Appearance</summary>
      <div class="cpf"><span>Filters</span>
        {#each [["brightness", "light", 1, 200], ["contrast", "contrast", 1, 200], ["saturation", "colour", 1, 300], ["blur", "blur", 0, 60]] as [key, label, plain, top]}
          <Num value={plain ? Math.round((c.grade?.[key] ?? 1) * 100) : (c.grade?.blur ?? 0)} min={0} max={top} step={1} unit={plain ? "%" : ""} {label} {...live((v, how) => change(c.id, x => { const g = { ...x.grade, [key]: plain ? v / 100 : v }; if (g[key] === plain) delete g[key]; if (Object.keys(g).length) x.grade = g; else delete x.grade; }, how))} />
        {/each}
      </div>
      {#if !scene}
        <div class="cpf"><span>Opacity</span><Num value={Math.round(k.opacity * 100)} min={0} max={100} step={1} unit="%" {...live((v, how) => setKeyed(c, "opacity", v / 100, how))} /></div>
        <div class="cpf"><span>Keys</span>
          <button class="btn small" aria-pressed={onKey} title="A keyframe at the playhead (G): with keys, x, y and opacity change from one to the next" onclick={() => toggleKey(c)}>{onKey ? "◆ Remove key" : "◇ Add key"}</button>
          {#if c.keys?.length}<small class="mono">{c.keys.length} {c.keys.length === 1 ? "key" : "keys"}</small><button class="tx" onclick={() => set("keys", null)}>Clear</button>{/if}
        </div>
      {/if}
    </details>
    {/if}
    <details class="sec" open><summary>Animation</summary>
    {#if video && !scene}
      <div class="cpf"><span title="Lite ones: what needs more is made in Motion">Animate</span>
        {#each [["anim_in", "in"], ["anim_out", "out"]] as [key, name]}
          <label class="chk">{name} <select value={c[key] ?? ""} onchange={e => set(key, e.target.value)}><option value="">none</option>{#each ["fade", "slide-up", "slide-down", "slide-left", "slide-right", "zoom", "pop"] as a}<option value={a}>{a}</option>{/each}</select></label>
        {/each}
      </div>
    {/if}
    {#if scene}
      <label class="cpf"><span>In</span>
        <select value={tin[0]} onchange={e => set("into", e.target.value === "cut" ? null : e.target.value + (tin[1] ? " " + tin[1] : ""))}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
        {#if tin[0] !== "cut" && tin[0] !== "match"}<Num value={+(tin[1] || 0)} min={0} max={3} step={0.05} unit="s" title="Its length; 0: the usual one" {...live((v, how) => set("into", tin[0] + (v ? " " + v : ""), how))} />{/if}
      </label>
    {:else if video}
      <label class="cpf"><span>Out</span>
        <select value={c.out ?? "cut"} onchange={e => set("out", e.target.value === "cut" ? null : e.target.value)}>
          {#each app.Q.transitions as n}<option value={n}>{n}</option>{/each}
        </select>
      </label>
    {/if}
    {#if video && !c.text && !c.style}
      <div class="cpf"><span>Move</span>
        <div class="seg">{#each MOVES as mv}<button aria-pressed={(c.move ?? "none") === mv} onclick={() => set("move", mv === "none" ? null : mv)}>{mv}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Fit</span>
        <div class="seg"><button aria-pressed={c.fit !== "contain"} onclick={() => set("fit", null)}>Fill</button><button aria-pressed={c.fit === "contain"} onclick={() => set("fit", "contain")}>Whole</button></div>
      </div>
    {/if}
    {#if !scene}
      <div class="cpf"><span>Fades</span>
        <Num value={c.fade_in ?? 0} min={0} max={5} step={0.05} unit="s" label="in" {...live((v, how) => set("fade_in", v || null, how))} />
        <Num value={c.fade_out ?? 0} min={0} max={5} step={0.05} unit="s" label="out" {...live((v, how) => set("fade_out", v || null, how))} />
      </div>
    {/if}
    </details>
    {#if !video}
    <details class="sec" open><summary>Sound</summary>
      <div class="cpf"><span>Volume</span><Num value={dB(c.gain ?? 1)} min={-40} max={12} step={0.5} unit="dB" title="Against the voice: 0 as the file is; drag or type" {...live((d, how) => set("gain", gainOf(d) === 1 ? null : gainOf(d), how))} />
        <div class="seg">{#each [["Quiet", -14], ["Under", -8], ["Even", 0], ["Loud", 4]] as [n, d]}<button aria-pressed={Math.abs(dB(c.gain ?? 1) - d) < 0.3} title="{d} dB" onclick={() => set("gain", d ? gainOf(d) : null)}>{n}</button>{/each}</div>
      </div>
      <div class="cpf"><span>Pan</span><Num value={Math.round((c.pan ?? 0) * 100)} min={-100} max={100} step={5} unit="" title="-100 left, 0 the middle, 100 right" {...live((v, how) => set("pan", v ? v / 100 : null, how))} /></div>
      <div class="cpf"><span></span>
        <label class="chk"><input type="checkbox" checked={!!c.duck} onchange={e => set("duck", e.target.checked || null)} /> Duck under the voice</label>
        <label class="chk"><input type="checkbox" checked={!!c.loop} onchange={e => set("loop", e.target.checked || null)} /> Loop</label>
      </div>
    </details>
    {/if}
    <details class="sec"><summary>Source</summary>
    {#if m?.kind === "video" || m?.kind === "audio"}
      <div class="cpf"><span>From</span><Num value={c.from ?? 0} min={0} step={0.1} unit="s" title="Seconds into its file where it starts" {...live((v, how) => set("from", v || null, how))} /></div>
    {/if}
    <label class="cpf"><span>Name</span><input type="text" value={c.label ?? ""} onchange={e => set("label", e.target.value.trim() || null)} /></label>
    </details>
    {/if}
  {/if}
</div>
