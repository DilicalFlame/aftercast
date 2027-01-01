<script>
  // What is chosen: where it is, how it looks and what it does.
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import Side from "../ui/Side.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Add from "./Add.svelte";
  import Bar from "./Bar.svelte";
  import Colour from "./Colour.svelte";
  import Field from "./Field.svelte";
  import Looks from "./Looks.svelte";
  import Param from "./Param.svelte";
  import Settings from "./Settings.svelte";
  import { align, spread } from "./geometry.js";
  import { ALL, O, arrange, behind, box, change, clampTo, docked, dockable, edit, frame, front, heard, linked, lock, looks, picked, plugin, put, reset, see, setFrame, setSound, show, slideFrame, title, u } from "./store.svelte.js";
  let { all, puts, onremove, tell } = $props();
  let list = $derived(picked()), l = $derived(list.length === 1 ? list[0] : null), id = $derived(l?.overlay), f = $derived(id && frame(id)), p = $derived(id && plugin(id)), i = $derived(l?.item);
  const PLAIN = { starting: 1, alert: 1, brb: 1, status: 1 }; // they draw a background of their own
  const SOUND = { alert: "A Super Chat", brb: "The break" };
  let b = $derived(l && box(l)), sample = $state({}), adding = $state(false);
  const place = more => change([l], l => put(l, { ...box(l), ...more }));
  const corner = (at, v) => place(at === "x" ? { cx: v / k + b.w / 2 } : { cy: v / k + b.h / 2 });
  let k = $derived(1 / u()); // OBS's pixels in one of ours
  const wide = v => { const w = Math.max(1, v) / k, h = O.view.keep ? b.h * w / b.w : b.h; place({ w, h, cx: b.cx + (w - b.w) / 2, cy: b.cy + (h - b.h) / 2 }); };
  const high = v => { const h = Math.max(1, v) / k, w = O.view.keep ? b.w * h / b.h : b.w; place({ w, h, cx: b.cx + (w - b.w) / 2, cy: b.cy + (h - b.h) / 2 }); };
  const cut = (side, v) => change([l], l => { const crop = [...l.item.crop]; crop[side] = Math.max(0, Math.round(v)); edit(l, { crop }); });
  function play() { // its sample once more, with its sound
    tell(id, "sound", { on: true });
    if (id === "alert") tell(id, "play", { sound: true, volume: O.d.sound.volume });
    else if (id === "starting") tell(id, "timer", { on: true });
    else tell(id, "scenario", { name: sample[id] ?? p.scenarios[0]?.name });
    setTimeout(() => tell(id, "sound", { on: O.view.sound }), 6000);
  }
  let samples = $derived(p?.scenarios.length > 1 && !f.dock), hasLook = $derived(id && (!PLAIN[id] || id === "status" || samples || docked(l) || looks(id).length));
  // The parts of the panel, by what is chosen: an overlay, a source of OBS, or nothing.
  const BLENDS = [["normal", "Normal"], ["additive", "Add"], ["subtract", "Subtract"], ["screen", "Screen"], ["multiply", "Multiply"], ["lighten", "Lighten"], ["darken", "Darken"]];
  const TABS = { set: ["gear", "Settings"], place: ["move", "Place"], look: ["drop", "Look"], sound: ["vol", "Sound"], filters: ["spark", "Filters"], all: ["layers", "All overlays"] };
  let tabs = $derived((id ? ["place", hasLook && "look", (groups.length || id === "status") && "set", SOUND[id] && "sound"].filter(Boolean) : l ? ["set", "place", "filters"] : !list.length && linked() && O.scene !== ALL ? ["all", "filters"] : ["all"]).map(t => ({ id: t, icon: TABS[t][0], label: TABS[t][1] })));
  let groups = $derived.by(() => { const out = []; for (const x of p?.params ?? []) { if (docked(l) && x.in_bar === false) continue; if (!out.length || (x.group && out.at(-1).name !== x.group)) out.push({ name: x.group || "Settings", params: [] }); out.at(-1).params.push(x); } return out; });
</script>

<Side name="overlays" label="What is chosen" {tabs} bind:at={O.part}>
{#snippet part(part)}
<section>
  {#if !list.length && part === "filters"}
    <header><Icon name="screen" size={19} /><h2 title={O.scene}>{O.scene}</h2></header>
    <Settings l={{ item: { source: O.scene } }} {part} />
  {:else if !list.length}
    <header><Icon name="vol" size={19} /><h2>Overlay sounds</h2></header>
    <Switch label="On" on={O.d.sound.enabled} set={enabled => setSound({ enabled })} />
    <Slide label="How loud" value={O.d.sound.volume} say={v => v + "%"} disabled={!O.d.sound.enabled} onchange={volume => setSound({ volume })} />
    {#if O.d.sound_skins.length > 1}<div class="set"><span>Kind</span><Choose label="Which sounds" value={O.d.sound.skin} options={O.d.sound_skins.filter(s => s !== "brb").map(s => [s, s[0].toUpperCase() + s.slice(1)])} pick={skin => setSound({ skin })} /></div>{/if}
    <Looks />
    <Add {puts} />
  {:else if !l}
    <header><Icon name="layers" size={19} /><h2>{list.length} chosen</h2></header>
    <h3>Line up</h3>
    <div class="two">{#each [["left", "Left"], ["top", "Top"], ["center", "Centre"], ["middle", "Middle"], ["right", "Right"], ["bottom", "Bottom"]] as [how, name]}<button class="btn" onclick={() => arrange(list, b => align(b, how))}>{name}</button>{/each}</div>
    {#if list.length > 2}<h3>Same space</h3><div class="two"><button class="btn" onclick={() => arrange(list, b => spread(b, true))}>Across</button><button class="btn" onclick={() => arrange(list, b => spread(b, false))}>Down</button></div>{/if}
    <h3>All of them</h3>
    <Switch label="Shown" on={list.every(l => l.on)} set={on => show(list, on)} />
    {#if list.some(l => l.item)}<Switch label="Locked" on={list.every(l => l.locked)} set={on => lock(list, on)} />
      <button class="btn out" onclick={onremove}><Icon name="trash" size={16} />Take them out</button>{/if}
  {:else if id}
    <header><Icon name={l.icon} size={19} /><h2>{l.name}</h2><button class="tool" title="Place, look and settings as they came" aria-label="Reset" onclick={() => reset(id)}><Icon name="undo" size={16} /></button></header>
    {#if part === "place"}
      {#if dockable(id)}<Switch label="In the status bar" on={f.dock} set={dock => setFrame(id, { dock })} />
        {#if f.dock && O.d.bar.marquee}<Switch label="Stays while the rest scrolls" on={f.pin} set={pin => setFrame(id, { pin })} />{/if}{/if}
      {#if !f.dock}
        <h3>Place</h3>
        <div class="two">
          <Field label="X" value={f.x} set={x => setFrame(id, { x: clampTo("x", x) })} /><Field label="Y" value={f.y} set={y => setFrame(id, { y: clampTo("y", y) })} />
          <Field label="Wide" value={f.width} set={v => setFrame(id, { width: clampTo("width", v) })} /><Field label="High" value={f.height} set={v => setFrame(id, { height: clampTo("height", v) })} />
          <Field label="Size" unit="%" value={f.size} set={v => setFrame(id, { size: clampTo("size", v) })} /><Field label="Turn" unit="°" value={f.rotate} set={v => setFrame(id, { rotate: clampTo("rotate", v) })} />
        </div>
      {/if}
      {#if p.replaces && !f.dock}<h3>Hide while these show</h3>
        <div class="chips">{#each all.length ? O.d.order.filter(o => o !== id && o !== "toast" && plugin(o)) : [] as o}{@const on = f.hide_when.includes(o)}{#if on || adding}<button aria-pressed={on} onclick={() => setFrame(id, { hide_when: on ? f.hide_when.filter(x => x !== o) : [...f.hide_when, o] })}>{title(o)}</button>{/if}{/each}
          <button class="more" aria-expanded={adding} onclick={() => (adding = !adding)}><Icon name={adding ? "check" : "plus"} size={14} />{adding ? "Done" : f.hide_when.length ? "More" : "Choose"}</button></div>{/if}
    {:else if part === "look"}
      <Looks {l} />
      {#if !PLAIN[id] || id === "status"}
        <Colour label="Background" value={f.bg || O.d.theme_bg} set={bg => setFrame(id, { bg })} />
        <Slide label="Solid" value={f.opacity} say={v => v + "%"} ontry={v => slideFrame(id, { opacity: v })} onchange={v => setFrame(id, { opacity: v })} />
        {#if id !== "status"}<div class="set"><span>Stands</span><Choose label="Stands" value={f.align} options={[["left", "Left"], ["center", "Centre"], ["right", "Right"]]} pick={align => setFrame(id, { align })} /></div>{/if}
      {/if}
      {#if samples}<h3>Shown here</h3><div class="set"><span title="Only in this picture, never on stream">Sample</span><Choose label="Sample" value={sample[id] ?? p.scenarios[0].name} options={p.scenarios.map(s => [s.name, s.name])} pick={s => { sample[id] = s; tell(id, "scenario", { name: s }); }} /></div>{/if}
    {:else if part === "sound"}
      <h3>Sound</h3>
        <Switch label="Play its sound" on={!f.mute} set={on => setFrame(id, { mute: !on })} />
        {#if id === "alert" && O.d.sounds.length}<div class="set"><span>Which one</span><Choose label="Which sound" value={f.sound} options={[["", "That of its look"], ...O.d.sounds.map(s => [s, s.split("/").at(-1).replace(/\.\w+$/, "")])]} pick={sound => setFrame(id, { sound })} /></div>{/if}
        <Slide label="How loud" title="For all overlays" value={O.d.sound.volume} say={v => v + "%"} disabled={f.mute} onchange={volume => setSound({ volume })} />
    {:else}
      {#if id === "status"}<Bar />{/if}
      {#each groups as g}<h3>{g.name}</h3>{#each g.params as x (x.key)}<Param {id} p={x} />{/each}{/each}
    {/if}
    {#if !f.dock && !["status", "keys"].includes(id)}<button class="btn try" onclick={play}><Icon name="play" size={16} />Try it</button>{/if}
  {:else}
    <header><Icon name={l.icon} size={19} /><h2 title={l.name}>{l.name}</h2></header>
    {#if part === "place"}
      {#if !heard(i.kind)}
        <h3>Place</h3>
        <div class="two">
          <Field label="X" value={(b.cx - b.w / 2) * k} set={v => corner("x", v)} /><Field label="Y" value={(b.cy - b.h / 2) * k} set={v => corner("y", v)} />
          <Field label="Wide" value={b.w * k} set={wide} /><Field label="High" value={b.h * k} set={high} />
          <Field label="Size" unit="%" digits={1} disabled={i.bounds} value={Math.abs(i.scale_x) * 100} set={v => { const s = Math.max(1, v) / 100 / Math.abs(i.scale_x); place({ w: b.w * s, h: b.h * s, cx: b.cx + b.w * (s - 1) / 2, cy: b.cy + b.h * (s - 1) / 2 }); }} />
          <Field label="Turn" unit="°" digits={1} value={b.r} set={r => place({ r })} />
        </div>
        <Switch label="Keep the shape" on={O.view.keep} set={keep => see({ keep })} />
        {#if !i.bounds}<h3>Cut from the edges</h3>
          <div class="two">{#each ["Left", "Right", "Top", "Bottom"] as name, side}<Field label={name} value={i.crop[side]} set={v => cut(side, v)} />{/each}</div>{/if}
        <div class="set"><span title="How it mixes with what is behind it">Blend</span><Choose label="Blend" value={i.blend} options={BLENDS} pick={blend => change([l], l => edit(l, { blend }))} /></div>
      {/if}
      <h3>Order</h3>
      <div class="two"><button class="btn" onclick={() => front([l])}>To the front</button><button class="btn" onclick={() => behind([l])}>To the back</button></div>
    {:else}<Settings {l} {part} />{/if}
  {/if}
</section>
{/snippet}
</Side>

<style>
  section { flex: 1; padding: 14px 16px 18px; overflow: auto; scrollbar-width: none; min-height: 0; }
  header { display: flex; align-items: center; gap: 10px; min-height: 34px; margin-bottom: 4px; } header > :global(svg) { color: var(--dim); flex: none; } h2 { flex: 1; font-size: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } header .tool { width: 32px; height: 32px; min-height: 0; margin-right: -8px; }
  h3 { font-size: 15px; margin: 14px 0 7px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 7px; margin-bottom: 7px; } .two .btn { justify-content: center; padding: 0; height: 36px; border-radius: 11px; background: var(--raised); color: var(--text); font-size: 14.5px; } .two .btn:hover { background: var(--hover); }
  .set { display: flex; align-items: center; justify-content: space-between; min-height: 34px; gap: 8px; } .set :global(.choose) { margin-right: -8px; min-width: 0; overflow: hidden; }
  .chips button { height: 32px; padding: 0 13px; min-height: 0; background: var(--raised); font-size: 14px; } .chips button[aria-pressed="true"] { background: var(--text); color: var(--page); } .chips .more { background: none; }
  .try, .out { width: 100%; justify-content: center; height: 40px; margin-top: 14px; background: var(--raised); color: var(--text); } .try:hover { background: var(--hover); } .out:hover { background: var(--red); color: var(--on-red); }
</style>
