<script>
  // One setting an overlay says it has.
  import Choose from "../ui/Choose.svelte";
  import Slide from "../ui/Slide.svelte";
  import Switch from "../ui/Switch.svelte";
  import Colour from "./Colour.svelte";
  import Field from "./Field.svelte";
  import { from, plugin, setParam } from "./store.svelte.js";
  let { id, p } = $props();
  let value = $derived(plugin(id).params_in_effect[p.key]);
  const set = v => setParam(id, p.key, v), within = v => Math.min(p.max ?? 1e9, Math.max(p.min ?? -1e9, v));
</script>

{#if p.type === "bool"}<Switch label={p.label} title={p.help} on={!!value} {set} />
{:else if p.type === "select"}<div class="set" title={p.help}><span>{p.label}</span><Choose label={p.label} {value} options={p.options.map(o => [o, o[0].toUpperCase() + o.slice(1)])} pick={set} /></div>
{:else if p.type === "range"}<Slide label={p.label} title={p.help} {value} min={p.min} max={p.max} step={p.step ?? 1} ontry={v => { from(value); setParam(id, p.key, v, false); }} onchange={set} />
{:else if p.type === "number"}<div class="num"><Field label={p.label} title={p.help} {value} step={p.step ?? 1} digits={Number.isInteger(p.step ?? 1) ? 0 : 2} set={v => set(within(v))} /></div>
{:else if p.type === "color"}<Colour label={p.label} {value} {set} />
{:else if p.type === "list"}<label title={p.help}><span>{p.label}</span><textarea class="txt" rows="3" spellcheck="false" value={(value ?? []).join("\n")} onchange={e => set(e.target.value.split("\n").map(x => x.trim()).filter(Boolean))}></textarea></label>
{:else}<label title={p.help}><span>{p.label}</span><input class="txt" spellcheck="false" {value} onchange={e => set(e.target.value)}></label>{/if}

<style>
  .set { display: flex; align-items: center; justify-content: space-between; min-height: 34px; gap: 8px; } .num { padding: 3px 0; }
  label { display: grid; gap: 4px; padding: 4px 0 6px; } textarea { resize: vertical; }
</style>
