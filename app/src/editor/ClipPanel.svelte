<script>
  // What is in hand, at the right: a picture, a title, a shape, a sound, the way one picture
  // comes in after another, or with nothing chosen the whole video.
  import { hint } from "../ui/actions.svelte.js";
  import { everyFrame } from "./frames.js";
  import { onMount } from "svelte";
  import { app, ui, toast, toEdit, audio } from "./core.svelte.js";
  import { tlx, clipById, trackOf, media, scenesTrack, change, removeClip, split, duplicate, MOVES, picked, keyed, into, setKeyed, toggleKey, align, spread, order, dB, gainOf, live, group, setCrop, trySeq, swap, hearClip, canHear, reverseClip, wayOf, trans, MOVED, LOOKS, lookOf, nameOf, clipUrl } from "./seq.svelte.js";
  import { restyle, fonts, loadFonts, merge, canMerge, redraw, restyled } from "./elements.svelte.js";
  import { menu } from "./pop.js";
  import Icon from "../ui/Icon.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Choose from "../ui/Choose.svelte";
  import Num from "./Num.svelte";
  import Way from "./Way.svelte";
  import Whole from "./Whole.svelte";
  onMount(() => { loadFonts().catch(() => {}); });

  let c = $derived(tlx.clip ? clipById(tlx.clip) : null);
  let t = $derived(c && trackOf(c)), m = $derived(c && media(c));
  let video = $derived(t?.kind === "video"), scene = $derived(t?.id === scenesTrack()), made = $derived(!!c?.text || !!c?.style);
  let n = $derived(picked().length), len = $derived(c ? toEdit(c.end) - toEdit(c.start) : 0);
  let nth = $derived(c ? app.Q.seq.clips.filter(x => x.track === c.track).sort((a, b) => a.start - b.start).findIndex(x => x.id === c.id) + 1 : 0);
  let what = $derived(!c ? "" : n > 1 ? `${n} chosen` : c.text ? `Title, ${len.toFixed(1)} seconds` : c.style ? `${c.style.kind === "overlay" ? "Over the picture" : "Shape"}, ${len.toFixed(1)} seconds`
    : !video ? `${t.name}, ${len > 90 ? "for the whole video" : len.toFixed(1) + " seconds"}` : `${m?.kind === "video" ? "Video" : "Picture"} ${nth}, ${len.toFixed(1)} seconds`);
  let face = $derived(!c || made || !video ? "" : c.asset && m?.thumb ? `asset/thumb/${c.asset}` : m?.kind === "image" ? clipUrl(c) : "");
  const set = (k, v, how) => change(c.id, x => { if (v === undefined || v === null || v === "") delete x[k]; else x[k] = v; }, how);

  // The playhead, followed: the values of an animated clip are those at it.
  let now = $state(0);
  $effect(() => everyFrame(() => { if (Math.abs(audio.currentTime - now) > 0.03) now = audio.currentTime; }));
  let k = $derived.by(() => { now; return c ? keyed(c, into(c)) : null; });
  let onKey = $derived.by(() => { now; return !!c?.keys?.some(y => Math.abs(y.at - into(c)) < 0.05); });
  let whole = $derived(c?.place ?? [0, 0, 1, scene ? 1 : 0]);
  const sized = (j, v, how) => { const p = [...whole]; p[j] = v; set("place", p, how); };

  // The tilt, in degrees back and aside; flat is not kept.
  let tilt = $derived(c?.tilt ?? [0, 0]);
  const flat = t => (t[0] || t[1] ? t : null);
  function turn3d(e) {
    const pad = e.currentTarget, x0 = e.clientX, y0 = e.clientY, from = tilt;
    const deg = v => Math.round(Math.max(-60, Math.min(60, v)));
    let to = null;
    const move = ev => { to = [deg(from[0] - ev.clientY + y0), deg(from[1] + ev.clientX - x0)]; set("tilt", flat(to), trySeq); };
    pad.setPointerCapture(e.pointerId);
    pad.addEventListener("pointermove", move);
    pad.addEventListener("pointerup", () => { pad.removeEventListener("pointermove", move); if (to) set("tilt", flat(to)); }, { once: true });
  }
  const leaf = shapes => (shapes[0]?.type === "group" ? leaf(shapes[0].shapes) : shapes[0] ?? {});
  const grade = (key, plain) => (v, how) => change(c.id, x => { const g = { ...x.grade, [key]: plain ? v / 100 : v }; if (g[key] === plain) delete g[key]; if (Object.keys(g).length) x.grade = g; else delete x.grade; }, how);
  const COMES = [["", "At once"], ["fade", "Fades"], ["slide-up", "Rises"], ["slide-down", "Falls"], ["slide-left", "From the right"], ["slide-right", "From the left"], ["zoom", "Zooms"], ["pop", "Pops"]];
  const LEAVES = COMES.map(([v, l]) => [v, { "slide-left": "To the left", "slide-right": "To the right" }[v] ?? l]);
  let open = $state({ place: true, cut: true, tilt: true, colour: false, points: false }); // the parts unfolded while it is moved
  const SIDES = [["left", 0, 0], ["mid", 0, 0.5], ["right", 0, 1], ["top", 1, 0], ["mid", 1, 0.5], ["bottom", 1, 1]];
  const ALIGN = ["To the left", "To the middle", "To the right", "To the top", "To the middle, up and down", "To the bottom"];
</script>

{#snippet part(id, name)}<button class="part" aria-expanded={open[id]} onclick={() => (open[id] = !open[id])}>{name}<Icon name={open[id] ? "down" : "right"} size={16} /></button>{/snippet}
{#snippet colour(name, value, on, to)}<div class="set"><span>{name}</span><span class="two">{#if value}<input type="color" aria-label={name} value={value.slice(0, 7)} onchange={e => to(e.target.value)}>{/if}<Switch label={name} hidden on={!!value} set={x => to(x ? on : "")} /></span></div>{/snippet}
{#snippet fills(s, to)}
  <div class="set"><span>Colour</span><input type="color" aria-label="Colour" value={s.color} onchange={e => to.color(e.target.value)}></div>
  {@render colour("Into another", s.color2, "#8b5cf6", to.color2)}
  {#if s.color2}<Slide label="Turned" value={s.angle} max={360} step={15} say={v => v + "°"} onchange={to.angle} />{/if}
  {@render colour("Outline", s.outline, "#000000", to.outline)}
  {#if s.outline}<Slide label="Outline's width" value={s.width} min={1} max={60} onchange={to.width} />{/if}
{/snippet}

<aside id="clippanel" class="panel" aria-label="What is in hand">
{#if c && ui.join === c.id}<Way {c} />
{:else if !c}<Whole />
{:else}
  <header>
    <span class="face" style:background-image={face ? `url(${JSON.stringify(face)})` : null}>{#if !face}<Icon name={c.text ? "text" : c.style ? "shape" : video ? "film" : /music/i.test(t.name) ? "music" : "vol"} size={20} />{/if}</span>
    <div class="grow">
      {#if c.text}<b class="say">{nameOf(c)}</b>{:else}<input class="name say" aria-label="Its name" value={nameOf(c)} onchange={e => set("label", e.target.value.trim() || null)} onkeydown={e => { if (e.key === "Enter") e.target.blur(); }}>{/if}
      <small>{what}</small>
    </div>
    {#if ui.moving}<button class="tool" title="Done" aria-label="Done moving" onclick={() => (ui.moving = false)}><Icon name="check" size={18} /></button>{/if}
  </header>
  <div class="box">
    {#if m && !m.found}<p class="bad">Its file is not found. Swap it for another.</p>{/if}

    {#if ui.moving && video}
      {@render part("place", "Place")}
      {#if open.place}
        <div class="nums">
          <Num label="X" value={+(k.x * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" base={0} {...live((v, how) => setKeyed(c, "x", v / 100, how))} />
          <Num label="Y" value={+(k.y * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" base={0} {...live((v, how) => setKeyed(c, "y", v / 100, how))} />
          <Num label="Wide" value={+(whole[2] * 100).toFixed(1)} min={0} max={400} step={0.5} unit="%" base={100} {...live((v, how) => sized(2, v / 100, how))} />
          <Num label="Tall" value={+(whole[3] * 100).toFixed(1)} min={0} max={400} step={0.5} unit="%" base={scene ? 100 : 0} title="How tall it is; 0: as its width asks" {...live((v, how) => sized(3, v / 100, how))} />
          <Num label="Turn" value={c.rotate ?? 0} min={-180} max={180} unit="°" base={0} {...live((v, how) => set("rotate", v || null, how))} />
          <button class="flip" onclick={e => menu(e, [["Left to right", () => set("flip_x", !c.flip_x || null), null, !!c.flip_x], ["Upside down", () => set("flip_y", !c.flip_y || null), null, !!c.flip_y]], { under: e.currentTarget })}><Icon name="swap" size={16} />Flip</button>
        </div>
        <div class="sides">{#each SIDES as [g, axis, at], i}<button title={ALIGN[i]} aria-label={ALIGN[i]} onclick={() => align(axis, at)}><svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d={axis === 0 ? (g === "left" ? "M3 2v14M6 6h9M6 12h5" : g === "right" ? "M15 2v14M3 6h9M7 12h5" : "M9 2v14M4 6h10M6 12h6") : g === "top" ? "M2 3h14M6 6v9M12 6v5" : g === "bottom" ? "M2 15h14M6 3v9M12 7v5" : "M2 9h14M6 4v10M12 6v6"} /></svg></button>{/each}
          <span class="grow"></span>
          <button title="In front of what it overlaps" onclick={() => order(true)}>Front</button><button title="Behind what it overlaps" onclick={() => order(false)}>Back</button></div>
        {#if n > 2}<div class="row"><button class="btn small raised bare" onclick={() => spread(0)}>Evenly across</button><button class="btn small raised bare" onclick={() => spread(1)}>Evenly down</button></div>{/if}
        {#if !made && scene}<Choose value={c.fit ?? ""} options={[["", "Fills its place"], ["contain", "All of it shows"]]} pick={v => set("fit", v || null)} label="How it fits" />{/if}
      {/if}
      {@render part("cut", "Cut off the sides")}
      {#if open.cut}<div class="nums">{#each [["left", "Left", c.crop?.[0] ?? 0], ["right", "Right", c.crop ? 1 - c.crop[0] - c.crop[2] : 0], ["top", "Top", c.crop?.[1] ?? 0], ["bottom", "Bottom", c.crop ? 1 - c.crop[1] - c.crop[3] : 0]] as [side, label, v]}<Num {label} value={Math.round(v * 100)} min={0} max={90} unit="%" base={0} {...live((x, how) => setCrop(c.id, { [side]: x / 100 }, how))} />{/each}</div>{/if}
      {@render part("tilt", "Tilt in space")}
      {#if open.tilt}<div class="tilt">
        <button class="pad" title="Drag to tilt it. Double click: flat" aria-label="Tilt: {tilt[0]} degrees back, {tilt[1]} aside" onpointerdown={turn3d} ondblclick={() => set("tilt", null)}><i style:transform="perspective(160px) rotateX({tilt[0]}deg) rotateY({tilt[1]}deg)" style:background-image={face ? `url(${JSON.stringify(face)})` : null}></i></button>
        <div>{#each ["Back", "Aside"] as label, i}<Num value={tilt[i]} min={-60} max={60} unit="°" base={0} {label} {...live((v, how) => set("tilt", flat(tilt.with(i, v)), how))} />{/each}</div></div>{/if}
      {@render part("colour", "Colours and blur")}
      {#if open.colour}<div class="nums">{#each [["brightness", "Light", 1, 200], ["contrast", "Contrast", 1, 200], ["saturation", "Colour", 1, 300], ["blur", "Blur", 0, 60]] as [key, label, plain, top]}<Num {label} value={plain ? Math.round((c.grade?.[key] ?? 1) * 100) : c.grade?.blur ?? 0} min={0} max={top} unit={plain ? "%" : ""} base={plain * 100} {...live(grade(key, plain))} />{/each}</div>{/if}
      {#if !scene}
        {@render part("points", "Movement points")}
        {#if open.points}<div class="row"><button class="btn small raised bare" title="It moves from one point to the next{hint("clip-key")}" onclick={() => toggleKey(c)}>{onKey ? "Take this point away" : "A point here"}</button>{#if c.keys?.length}<button class="quiet" onclick={() => set("keys", null)}>Clear all {c.keys.length}</button>{/if}</div>{/if}
      {/if}
      {#if c.place || c.rotate || c.keys?.length || c.crop || c.tilt}<button class="quiet" onclick={() => change(c.id, x => { for (const y of ["place", "rotate", "keys", "crop", "tilt", "flip_x", "flip_y"]) delete x[y]; })}><Icon name="undo" size={16} />As it was at first</button>{/if}
    {:else}
      {#if c.text}
        {@const s = c.style ?? { font: "", size: 96, weight: 700, color: "#ffffff", back: "", outline: "", shadow: true }}
        {@const wear = patch => restyle(c.id, patch)}
        <textarea class="txt say" rows="1" aria-label="The words" value={c.text} onchange={e => { const words = e.target.value.trim() || "Title"; c.style ? restyle(c.id, {}, words) : set("text", words); }}></textarea>
        <button class="font" style:font-family="'{s.font}', var(--ui)" onclick={e => menu(e, fonts.families.length ? fonts.families.map(f => [f, () => wear({ font: f }), null, s.font === f]) : [["No fonts yet: get them under Add, Text", () => {}]], { under: e.currentTarget })}><span class="grow">{s.font || "As it is"}</span><Icon name="down" size={16} /></button>
        <div class="chips strip face_"><button aria-pressed={s.weight < 700} onclick={() => wear({ weight: 400 })}>Normal</button><button aria-pressed={s.weight >= 700} onclick={() => wear({ weight: 700 })}>Bold</button><span class="grow"></span>
          {#each [["left", "M3 4h12M3 9h7M3 14h10"], ["center", "M3 4h12M6 9h6M4 14h10"], ["right", "M3 4h12M8 9h7M5 14h10"]] as [a, d]}<button class="al" aria-pressed={(s.align ?? "center") === a} aria-label="Lines to the {a}" title="Lines to the {a}" onclick={() => wear({ align: a })}><svg width="18" height="18" viewBox="0 0 18 18" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path {d} /></svg></button>{/each}</div>
        <div class="set"><span>Size</span><Num plain value={s.size} min={12} max={400} step={2} title="Size" onchange={v => wear({ size: v })} /></div>
        <div class="set"><span>Letters</span><input type="color" aria-label="The letters' colour" value={s.color} onchange={e => wear({ color: e.target.value })}></div>
        {@render colour("Box behind", s.back, "#000000", v => wear({ back: v }))}
        {@render colour("Outline", s.outline, "#000000", v => wear({ outline: v }))}
        <Switch label="Shadow" on={!!s.shadow} set={v => wear({ shadow: v })} />
      {:else if c.style?.kind === "draw"}
        {@const first = leaf(c.style.drawing.shapes)}
        {@const all = patch => redraw(c.id, { ...c.style.drawing, shapes: restyled(c.style.drawing.shapes, patch) })}
        {@render fills({ color: (first.gradient?.[0] ?? first.fill ?? "#ffffff").slice(0, 7), color2: first.gradient?.[1], angle: first.angle ?? 0, outline: first.outline, width: first.outline_width ?? 8 }, {
          color: v => all(first.gradient ? { gradient: [v, first.gradient[1]] } : { fill: v }),
          color2: v => all(v ? { gradient: [first.gradient?.[0] ?? first.fill ?? "#ffffff", v] } : { gradient: undefined, fill: first.gradient?.[0] ?? first.fill }),
          angle: v => all({ angle: v }), outline: v => all({ outline: v || undefined, outline_width: v ? first.outline_width ?? 8 : undefined }), width: v => all({ outline_width: v }),
        })}
      {:else if c.style?.kind === "shape"}
        {@const s = c.style}
        {@render fills({ color: s.color, color2: s.color2, angle: s.angle ?? 0, outline: s.outline, width: s.outlineWidth ?? 8 }, { color: v => restyle(c.id, { color: v }), color2: v => restyle(c.id, { color2: v }), angle: v => restyle(c.id, { angle: v }), outline: v => restyle(c.id, { outline: v }), width: v => restyle(c.id, { outlineWidth: v }) })}
      {:else if c.style}<div class="set"><span>Colour</span><input type="color" aria-label="Colour" value={c.style.color} onchange={e => restyle(c.id, { color: e.target.value })}></div>
      {/if}

      {#if video}
        {#if c.style?.kind !== "overlay"}
          <div class="row">
            {#if !made}<button class="btn small raised" onclick={() => swap(c)}><Icon name="swap" size={18} />Swap</button>{/if}
            <button class="btn small raised" title="On the picture: where it is, how large, turned" onclick={() => (ui.moving = true)}><Icon name="fit" size={18} />Move</button>
            {#if canHear(c)}<button class="btn small raised" title="Its own sound, alone" onclick={() => hearClip(c)}><Icon name="play" size={18} />Hear</button>
            {:else if !scene}<button class="btn small raised" title="It moves from one point to the next" onclick={() => { ui.moving = true; open.points = true; toggleKey(c); }}><Icon name="spark" size={18} />Animate</button>{/if}
          </div>
        {/if}
        {#if !made}
          <div class="nums">
            <Num label="X" value={+(k.x * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" base={0} {...live((v, how) => setKeyed(c, "x", v / 100, how))} />
            <Num label="Y" value={+(k.y * 100).toFixed(1)} min={-100} max={100} step={0.5} unit="%" base={0} {...live((v, how) => setKeyed(c, "y", v / 100, how))} />
            <Num label="Size" value={+(whole[2] * 100).toFixed(1)} min={5} max={400} step={0.5} unit="%" base={100} {...live((v, how) => { const p = [...whole], r = v / 100 / (p[2] || 1); p[0] += (p[2] - v / 100) / 2; p[1] += (p[3] - p[3] * r) / 2; p[3] *= r; p[2] = v / 100; set("place", p, how); })} />
            <Num label="Turn" value={c.rotate ?? 0} min={-180} max={180} unit="°" base={0} {...live((v, how) => set("rotate", v || null, how))} />
            {#if m?.kind === "video"}<Num label="Starts at" value={c.from ?? 0} min={0} max={Math.max(1, m.len ?? 3600)} step={0.1} unit=" s" base={0} title="Where in its file it starts" {...live((v, how) => set("from", v || null, how))} />{/if}
          </div>
        {/if}
        {#if scene}
          <div class="set"><span>Comes in</span><button class="opens" onclick={() => (ui.join = c.id)}>{wayOf(c.into)}{trans(c.into) ? `, ${trans(c.into).d} s` : ""}<Icon name="right" size={16} /></button></div>
        {:else}
          <div class="set"><span>Comes in</span><Choose value={c.anim_in ?? ""} options={COMES} pick={v => set("anim_in", v)} label="Comes in" /></div>
          <div class="set"><span>Leaves</span><Choose value={c.anim_out ?? ""} options={LEAVES} pick={v => set("anim_out", v)} label="Leaves" /></div>
        {/if}
        {#if !made}
          <div class="set"><span>Moves</span><Choose value={c.move ?? "none"} options={MOVES.map(x => [x, MOVED[x]])} pick={v => set("move", v === "none" ? null : v)} label="Moves" /></div>
          <div class="set"><span>Look</span><button class="opens" onclick={e => menu(e, LOOKS.map(([name, g]) => [name, () => set("grade", g), null, lookOf(c.grade) === name]), { under: e.currentTarget })}>{lookOf(c.grade)}<Icon name="down" size={16} /></button></div>
        {/if}
        {#if m?.kind === "video"}<Switch label="Backwards" on={!!c.unreversed} set={() => reverseClip(c.id)} />{/if}
        {#if !scene}
          <Slide label="See through" value={Math.round((1 - k.opacity) * 100)} say={v => v + "%"} {...live((v, how) => setKeyed(c, "opacity", 1 - v / 100, how))} />
          <Slide label="Fades in over" value={c.fade_in ?? 0} max={3} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_in", v || null, how))} />
          <Slide label="Fades out over" value={c.fade_out ?? 0} max={3} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_out", v || null, how))} />
        {/if}
      {:else}
        <div class="row"><button class="btn small raised" onclick={() => swap(c)}><Icon name="swap" size={18} />Swap</button><button class="btn small raised" onclick={() => hearClip(c)}><Icon name="play" size={18} />Play alone</button></div>
        <Slide label="Loudness" value={dB(c.gain ?? 1)} min={-40} max={12} step={0.5} say={v => (v > 0 ? "+" : "") + v + " dB"} {...live((d, how) => set("gain", gainOf(d) === 1 ? null : gainOf(d), how))} />
        <div class="chips strip">{#each [["Quiet", -14], ["Under", -8], ["Even", 0], ["Loud", 4]] as [name, d]}<button aria-pressed={Math.abs(dB(c.gain ?? 1) - d) < 0.3} title="{d} dB" onclick={() => set("gain", d ? gainOf(d) : null)}>{name}</button>{/each}</div>
        <Switch label="Goes down when you speak" on={!!c.duck} set={v => set("duck", v || null)} />
        <Switch label="Starts again at its end" on={!!c.loop} set={v => set("loop", v || null)} />
        <Slide label="Left or right" value={Math.round((c.pan ?? 0) * 100)} min={-100} max={100} step={5} say={v => (v ? Math.abs(v) + (v < 0 ? " left" : " right") : "Middle")} {...live((v, how) => set("pan", v ? v / 100 : null, how))} />
        <Slide label="Fades in over" value={c.fade_in ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_in", v || null, how))} />
        <Slide label="Fades out over" value={c.fade_out ?? 0} max={5} step={0.1} say={v => v.toFixed(1) + " s"} {...live((v, how) => set("fade_out", v || null, how))} />
        <div class="set"><span>Starts at</span><Num plain value={c.from ?? 0} min={0} step={0.1} unit=" s" title="Where in its file it starts" {...live((v, how) => set("from", v || null, how))} /></div>
      {/if}
      {#if n > 1}
        <div class="row">
          <button class="btn small raised bare" onclick={() => group(!c.group)}>{c.group ? "Take apart" : "Make one group"}</button>
          {#if picked().filter(id => clipById(id) && canMerge(clipById(id))).length > 1}<button class="btn small raised bare" onclick={e => menu(e, [["Into one", () => merge("union")], ["Cut the others out", () => merge("subtract")], ["Only where they meet", () => merge("intersect")], ["All but where they meet", () => merge("exclude")]], { under: e.currentTarget })}>Join the shapes</button>{/if}
        </div>
      {/if}
      {#if c.style?.kind === "draw"}
        <details><summary>Its drawing, as code</summary><textarea class="txt mono" rows="8" spellcheck="false" value={JSON.stringify(c.style.drawing, null, 1)} onchange={e => { try { redraw(c.id, JSON.parse(e.target.value)); } catch (x) { toast("Not a drawing: " + x.message, true); } }}></textarea></details>
      {/if}
    {/if}
  </div>
  <footer>
    <button title="At the playhead{hint("clip-split")}" onclick={() => split()}><Icon name="split" size={18} />Split</button>
    <button title="Another beside it{hint("duplicate")}" onclick={() => duplicate()}><Icon name="copy" size={18} />Copy</button>
    <button title="Take it off{hint("clip-remove")}" onclick={() => removeClip()}><Icon name="trash" size={18} />Remove</button>
  </footer>
{/if}
</aside>

<style>
  textarea { flex: none; min-height: 60px; }
  aside { min-height: 0; overflow: hidden; display: flex; flex-direction: column; border-radius: 24px; background: var(--panel); }
  header { display: flex; align-items: center; gap: 12px; padding: 14px 14px 8px; background: none; position: static; height: auto; }
  .face { width: 56px; height: 40px; border-radius: 10px; background: var(--raised) center / cover; display: grid; place-items: center; flex: none; }
  header b, .name { font: 600 17px var(--head); width: 100%; border: 0; background: none; outline: none; padding: 0; text-overflow: ellipsis; overflow: hidden; white-space: nowrap; display: block; } .name:focus { box-shadow: 0 2px 0 var(--marigold); }
  small { color: var(--dim); font-size: 14px; }
  .box { flex: 1; min-height: 0; overflow: hidden auto; padding: 4px 16px 10px; display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 6px; }
  .row { display: flex; gap: 5px; margin: 2px -2px 6px; } .row .btn { flex: 1 1 auto; justify-content: center; padding: 0 8px; gap: 7px; white-space: nowrap; }
  .nums { margin: 0 -2px 4px; }
  .chips { margin: 0 -4px; } .chips button { padding: 0 13px; }
  .face_ { gap: 0; } .al { padding: 0 7px !important; } .face_ .al[aria-pressed="true"] { background: none; color: var(--marigold-text); }
  .font { display: flex; align-items: center; height: 40px; padding: 0 12px; border-radius: 12px; background: var(--raised); text-align: left; font-weight: 500; } .font:hover { background: var(--hover); }
  .two { display: flex; align-items: center; gap: 10px; }
  .opens { display: flex; align-items: center; gap: 6px; font-weight: 600; } .opens :global(svg) { color: var(--dim); } .opens:hover { color: var(--marigold-text); }
  .part { display: flex; align-items: center; justify-content: space-between; width: 100%; min-height: 34px; font-weight: 600; } .part :global(svg) { color: var(--dim); } .part[aria-expanded="false"] { color: var(--dim); font-weight: 500; }
  .sides { display: flex; align-items: center; margin: 0 -6px; } .sides button { height: 32px; min-width: 30px; padding: 0 5px; border-radius: 9px; display: grid; place-items: center; color: var(--dim); font-size: 14px; font-weight: 500; } .sides button:hover { background: var(--hover); color: var(--text); }
  .flip { display: flex; align-items: center; justify-content: center; gap: 8px; border-radius: 10px; background: var(--raised); font-weight: 600; font-size: 14.5px; } .flip:hover { background: var(--hover); }
  .tilt { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; margin: 0 -2px; } .tilt div { display: grid; gap: 8px; } .pad { border-radius: 12px; background: var(--raised); display: grid; place-items: center; cursor: grab; touch-action: none; overflow: hidden; } .pad i { width: 62px; height: 36px; border-radius: 6px; background: var(--dim) center / cover; }
  summary { color: var(--dim); cursor: pointer; padding: 6px 0; } details .txt { font-size: 12px; }
  footer { display: flex; justify-content: space-between; padding: 6px 10px 12px; } footer button { display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 9px; border-radius: 11px; color: var(--dim); font-weight: 500; } footer button:hover { background: var(--raised); color: var(--text); }
</style>
