<script>
  // The whole recording at a glance: its sound, its chapters, what was cut, what was marked.
  import { clock } from "../lib/time.js";
  import Icon from "../ui/Icon.svelte";
  import { L, at, length, voice } from "./live.svelte.js";
  let { own } = $props();
  let v = $derived(L.v), all = $derived(Math.max(1, length(v)));
  const N = 170;
  let x = $derived(s => `${Math.min(100, (s / all) * 100)}%`);
  let bars = $derived.by(() => { // the loudest second of each stretch; what was not heard stays flat
    const s = voice.of === v.session ? voice.s : [];
    return Array.from({ length: N }, (_, i) => { let top = 0; for (let j = Math.floor(i * all / N); j <= (i + 1) * all / N; j++) top = Math.max(top, s[j] ?? 0); return top; });
  });
  let cuts = $derived(v.state.retakes.map(([a, b]) => [at(v, a) ?? 0, at(v, b) ?? 0]).filter(([a, b]) => b > a));
  let gone = $derived(cuts.reduce((n, [a, b]) => n + b - a, 0));
  let pins = $derived([...v.state.marks.map(([t, w]) => [at(v, t), "star", w || "Good moment"]), ...v.state.notes.map(([t, w]) => [at(v, t), "note", w])].filter(p => p[0] != null));
</script>

<section class="panel"><header><h2>Takes</h2><p>{clock(all - gone)} kept{gone ? `, ${clock(gone)} cut. Nothing is deleted from the file.` : ""}</p></header>
  <div class="strip">
    <svg viewBox="0 0 {N * 2} 100" preserveAspectRatio="none" aria-hidden="true">{#each bars as h, i}<rect x={i * 2 + 0.4} width="1.1" y={50 - 2 - h * 44} height={4 + h * 88} />{/each}</svg>
    {#each own as c, i (c.cid)}<b class="ch" style:left={x(c.at)} style:max-width="{((own[i + 1]?.at ?? all) - c.at) / all * 100}%">{c.title}</b>{/each}
    {#each cuts as [a, b]}<i class="cut" style:left={x(a)} style:width="{(b - a) / all * 100}%" title="{Math.round(b - a)} seconds, left out of the edit">{#if (b - a) / all > 0.03}<Icon name="cut" size={14} />{/if}</i>{/each}
    {#each pins as [s, icon, w]}<span class:note={icon === "note"} style:left={x(s)} title={w}><Icon name={icon} size={15} /></span>{/each}
    <i class="now"></i>
  </div></section>

<style>
  section { grid-column: 1 / -1; padding: 14px 20px; min-height: 0; display: flex; flex-direction: column; } header { display: flex; justify-content: space-between; align-items: center; } h2 { font-size: 20px; } p { color: var(--dim); font-size: 14.5px; }
  .strip { position: relative; flex: 1; min-height: 90px; margin: 8px 6px 0 0; } svg { position: absolute; left: 0; top: 26px; width: 100%; height: calc(100% - 52px); border-radius: 12px; background: var(--raised); } rect { fill: var(--dim); }
  .ch { position: absolute; top: 0; bottom: 26px; border-left: 2px solid var(--text); padding-left: 9px; font-size: 13.5px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; pointer-events: none; }
  .cut { position: absolute; top: 26px; bottom: 26px; min-width: 3px; background: var(--ink); border: 1.5px dashed var(--faint); border-radius: 7px; display: grid; place-items: center; }
  span { position: absolute; bottom: 0; transform: translateX(-50%); color: var(--marigold-text); } .note { color: var(--dim); } .now { position: absolute; right: -3px; top: 0; bottom: 22px; width: 3px; border-radius: 2px; background: var(--marigold); }
</style>
