<script>
  // What OBS says a source has: what it shows first, then its filters and all the rest.
  import { pathsOf } from "../lib/api.js";
  import { fail } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Colour from "./Colour.svelte";
  import Field from "./Field.svelte";
  import { O, behind, editSource, front } from "./store.svelte.js";
  let { l, first = false } = $props();
  let s = $derived(O.source?.source === l.item.source ? O.source : null), opened = $state(null), all = $state(false), plus = $state();
  const MAIN = { video_device_id: "Uses", device_id: "Uses", monitor_id: "Shows", monitor: "Shows", window: "Shows", text: "Text", url: "Address", file: "Picture", local_file: "File", color: "Colour" };
  const NAMES = { chroma_key_filter_v2: "Green screen", color_key_filter_v2: "Colour key", luma_key_filter_v2: "Brightness key", color_filter_v2: "Colour correction", crop_filter: "Crop", scale_filter: "Scaling", mask_filter_v2: "Mask", sharpness_filter_v2: "Sharpen", scroll_filter: "Scroll", gpu_delay: "Delay", gain_filter: "Gain", noise_suppress_filter_v2: "Less noise", noise_gate_filter: "Noise gate", compressor_filter: "Compressor", limiter_filter: "Limiter", expander_filter: "Expander", invert_polarity_filter: "Invert polarity", async_delay_filter: "Video delay", vst_filter: "VST plugin", clut_filter: "LUT", basic_eq_filter: "Equaliser" };
  const named = k => NAMES[k] ?? words(k.replace(/_filter(_v\d)?$/, ""));
  const words = k => { const t = k.replace(/_/g, " "); return t[0].toUpperCase() + t.slice(1); };
  let main = $derived(s ? Object.keys(MAIN).filter(k => k in s.settings || k in s.defaults || s.choices[k]) : []);
  const value = (o, k) => (k in o.settings ? o.settings[k] : o.defaults[k]);
  const keys = o => [...new Set([...Object.keys(o.defaults ?? {}), ...Object.keys(o.settings ?? {})])].filter(k => !k.startsWith("_") && ["string", "number", "boolean"].includes(typeof value(o, k)));
  const set = (k, v) => { s.settings[k] = v; editSource(s.source, { settings: { [k]: v } }); };
  const tune = (f, k, v) => { f.settings[k] = v; editSource(s.source, { filter: f.name, filter_settings: { [k]: v } }); };
  // OBS keeps a colour as a number, its red last.
  const hex = n => "#" + [n & 255, (n >> 8) & 255, (n >> 16) & 255].map(x => x.toString(16).padStart(2, "0")).join("").toUpperCase();
  const number = (h, was) => ((was ?? 0xff000000) & 0xff000000 | parseInt(h.slice(5, 7) + h.slice(3, 5) + h.slice(1, 3), 16)) >>> 0;
  async function files(e, k) { try { const [path] = await pathsOf(e.target.files); if (path) set(k, path); } catch (x) { fail(x); } }
  function add(kind) { let name = named(kind), n = 2; const taken = s.filters.map(f => f.name); while (taken.includes(name)) name = `${named(kind)} ${n++}`; s.filters.push({ name, kind, enabled: true, index: s.filters.length, settings: {}, defaults: {} }); opened = name; editSource(s.source, { filter: name, add_filter: kind }); }
  const more = (e, f, i) => menu(e, [i ? ["Earlier", () => editSource(s.source, { filter: f.name, filter_index: i - 1 })] : undefined, i < s.filters.length - 1 ? ["Later", () => editSource(s.source, { filter: f.name, filter_index: i + 1 })] : undefined, ["Take it away", () => { s.filters = s.filters.filter(x => x !== f); editSource(s.source, { filter: f.name, filter_remove: true }); }, { bad: true }]].filter(Boolean));
</script>

{#snippet setting(o, k, change, name = words(k))}
  {@const v = value(o, k)}{@const list = o.choices?.[k]}
  {#if list?.length}<div class="set"><span>{name}</span><Choose label={name} value={JSON.stringify(v)} options={list.map(([n, x]) => [JSON.stringify(x), n || "None"])} pick={x => change(k, JSON.parse(x))} /></div>
  {:else if /colou?r/.test(k) && typeof v === "number" && v > 255}<Colour label={name} value={hex(v)} set={h => change(k, number(h, v))} />
  {:else if typeof v === "boolean"}<Switch label={name} on={v} set={x => change(k, x)} />
  {:else if typeof v === "number"}{#if v >= 0 && v <= 1 && !Number.isInteger(o.defaults?.[k] ?? v)}<Slide label={name} value={v} max={1} step={0.01} say={x => Math.round(x * 100) + "%"} onchange={x => change(k, x)} />{:else}<div class="num"><Field label={name} value={v} digits={3} set={x => change(k, x)} /></div>{/if}
  {:else}<label class="long"><span>{name}</span>{#if k === "text"}<textarea class="txt" rows="2" value={v ?? ""} onchange={e => change(k, e.target.value)}></textarea>{:else}<input class="txt" spellcheck="false" value={v ?? ""} onchange={e => change(k, e.target.value)}>{/if}</label>{/if}
{/snippet}

{#if s && first}
  {#each main as k}
    {#if k === "file" || k === "local_file"}<div class="set"><span>{MAIN[k]}</span><label class="file" title={value(s, k)}><b>{String(value(s, k) ?? "").split(/[\\/]/).at(-1) || "Choose"}</b><input type="file" accept={k === "file" ? "image/*" : "video/*,audio/*"} class="sr" onchange={e => files(e, k)}></label></div>
    {:else}{@render setting(s, k, set, MAIN[k])}{/if}
  {/each}
{:else if s}
  <h3>Filters</h3>
  {#each s.filters as f, i (f.name)}
    <div class="filter" class:off={!f.enabled} role="presentation" oncontextmenu={e => more(e, f, i)}><button class="what" aria-expanded={opened === f.name} onclick={() => (opened = opened === f.name ? null : f.name)}>{f.name}</button><button class="eye" title={f.enabled ? "Turn it off" : "Turn it on"} aria-label={f.enabled ? "Turn it off" : "Turn it on"} onclick={() => { f.enabled = !f.enabled; editSource(s.source, { filter: f.name, filter_enabled: f.enabled }); }}><Icon name={f.enabled ? "eye" : "eyeoff"} size={16} /></button><button class="eye" title="More" aria-label="More" onclick={e => more(e, f, i)}><Icon name="more" size={16} /></button></div>
    {#if opened === f.name}<div class="inside">{#each keys(f) as k (k)}{@render setting(f, k, (k, v) => tune(f, k, v))}{:else}<p>It has no settings.</p>{/each}</div>{/if}
  {/each}
  <button class="btn plus" bind:this={plus} onclick={e => menu(e, s.filter_kinds.map(k => [named(k), () => add(k)]), { under: plus })}><Icon name="plus" size={16} />Add a filter</button>
  <h3>Order</h3>
  <div class="two"><button class="btn" onclick={() => front([l])}>To the front</button><button class="btn" onclick={() => behind([l])}>To the back</button></div>
  <button class="rest" aria-expanded={all} onclick={() => (all = !all)}><span class:shut={!all}><Icon name="down" size={14} /></span>Everything OBS has for it</button>
  {#if all}{#each keys(s).filter(k => !main.includes(k)).slice(0, 60) as k (k)}{@render setting(s, k, set)}{/each}{/if}
{/if}

<style>
  h3 { font-size: 15px; margin: 14px 0 7px; } p { color: var(--dim); }
  .set { display: flex; align-items: center; justify-content: space-between; min-height: 36px; gap: 10px; } .set > span { flex: none; } .set :global(.choose) { margin-right: -8px; min-width: 0; overflow: hidden; }
  .long { display: grid; gap: 4px; padding: 4px 0 6px; } textarea { resize: vertical; } .num { padding: 3px 0; }
  .file { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 6px 10px; margin-right: -10px; border-radius: 10px; cursor: pointer; } .file:hover { background: var(--raised); }
  .filter { display: flex; align-items: center; height: 36px; border-radius: 11px; background: var(--raised); margin-bottom: 6px; padding-right: 4px; } .filter:hover { background: var(--hover); } .what { flex: 1; min-height: 0; height: 100%; text-align: left; padding: 0 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .off .what { color: var(--dim); } .eye { width: 28px; height: 28px; min-height: 0; display: grid; place-items: center; color: var(--dim); } .eye:hover { color: var(--text); }
  .inside { padding: 0 4px 8px 12px; } .plus { height: 36px; padding: 0 12px; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 7px; } .two .btn { justify-content: center; padding: 0; height: 36px; border-radius: 11px; background: var(--raised); color: var(--text); font-size: 14.5px; } .two .btn:hover { background: var(--hover); }
  .rest { display: flex; align-items: center; gap: 8px; margin-top: 12px; color: var(--dim); font-weight: 500; } .rest:hover { color: var(--text); } .rest span { display: grid; transition: rotate .12s; } .shut { rotate: -90deg; }
</style>
