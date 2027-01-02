<script>
  // Where a sound is heard: a hall, a phone, the room next door. And what else is done to it for
  // effect. A place is picked by its picture; picked again, it is taken off.
  import Slide from "../../ui/Slide.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { live } from "../seq/clips.svelte.js";
  import { PLACES, placeOf } from "./places.js";
  import { stepOf, withStep } from "./strips.js";
  let { chain, set } = $props();
  const ICON = { hall: "hall", church: "church", room: "room", phone: "phone", radio: "radio", "next-door": "door" };
  let at = $derived(placeOf(stepOf(chain, "place")?.values)), echo = $derived(stepOf(chain, "echo")?.values);
  const put = (name, values, how) => set(withStep(chain, name, values), how);
  const much = name => { const s = stepOf(chain, name); return Math.round((s ? s.values?.amount ?? 0.5 : 0) * 100); };
  const say = v => (v ? v + "%" : "None");
</script>

<h3>Heard in</h3>
<div class="grid" role="group" aria-label="Where it is heard">
  {#each PLACES as [name, words] (name)}<button aria-pressed={at?.name === name} onclick={() => put("place", at?.name === name ? null : { in: name })}><Icon name={ICON[name]} size={20} /><span>{words}</span></button>{/each}
</div>
<Slide label="How much" disabled={!at} value={Math.round((at?.there ?? 0) * 100)} min={at ? 5 : 0} {say} {...live((v, how) => put("place", { in: at.name, amount: v / 100 }, how))} />
<Slide label="Echo" value={echo ? Math.round((echo.amount ?? 0.4) * 100) : 0} {say} {...live((v, how) => put("echo", v ? { ...echo, amount: v / 100 } : null, how))} />
<Slide label="Echo after" disabled={!echo} value={echo?.time ?? 0.3} min={0.05} max={2} step={0.05} say={v => (echo ? v.toFixed(2) + " s" : "")} {...live((v, how) => put("echo", { amount: 0.4, ...echo, time: v }, how))} />
<Slide label="Chorus" title="As if several did it together" value={much("chorus")} {say} {...live((v, how) => put("chorus", v ? { amount: v / 100 } : null, how))} />
<Slide label="Coarse" title="As from an old machine" value={much("crush")} {say} {...live((v, how) => put("crush", v ? { amount: v / 100 } : null, how))} />

<style>
  h3 { font: 600 15.5px var(--ui); margin: 14px 0 6px; }
  .grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; margin-bottom: 4px; }
  button { height: 58px; border-radius: 12px; background: var(--raised); display: grid; place-items: center; align-content: center; gap: 4px; font-size: 13.5px; font-weight: 500; color: var(--dim); min-width: 0; } button:hover { background: var(--hover); color: var(--text); } [aria-pressed="true"] { background: var(--text); color: var(--page); } [aria-pressed="true"]:hover { background: var(--text); color: var(--page); }
</style>
