<script>
  // The shorts, clips and topic videos made of the recording, and the export of them all.
  import { untrack } from "svelte";
  import { app, ui, clock, askBusy, canAsk, stop, exporting } from "../core.svelte.js";
  import { menu } from "../../ui/Menu.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { KINDS, STATE } from "./looks.js";
  import { inBatch, progress, remaking, exportThese } from "./exports.js";
  // src: the picture they are cut from. onfind: Claude looks for more. onfresh: one is begun by hand.
  let { items, src, onfind, onfresh } = $props();
  let V = $derived(app.V);
  // What the list shows: the kinds and the states ticked in the filter; none ticked, all.
  const FILTERS = [["kind", KINDS], ["state", [["new", "Not exported"], ["changed", "Changed"], ["exported", "Exported"]]]];
  let only = $state(JSON.parse(localStorage.getItem("vfilter") || "[]"));
  let shown = $derived(items.filter(x => FILTERS.every(([key, list]) => {
    const on = list.filter(([k]) => only.includes(k)).map(([k]) => k);
    return !on.length || on.includes(key === "kind" ? x.item.kind : x.state);
  })));
  const filterMenu = e => menu(e, FILTERS.flatMap(([, list], i) => [...(i ? [null] : []), ...list.map(([k, name]) => [name, () => { only = only.includes(k) ? only.filter(x => x !== k) : [...only, k]; localStorage.setItem("vfilter", JSON.stringify(only)); }, { on: only.includes(k) }])]), { under: e.currentTarget });
  let todo = $derived(items.filter(x => x.state !== "exported" && !x.errors.length && !inBatch(x.item.id)));
  const stand = x => (x.errors.length ? ["red", "Cannot export"] : STATE[x.state]);
  const version = x => encodeURIComponent(x.item.slug + x.length + x.state);
  // What a row shows before its first export: a frame from its middle, cut as it will be.
  let pics = $state({});
  const picKey = x => `${x.item.id} ${x.cuts[0]?.start} ${x.item.vertical?.x ?? ""}`;
  $effect(() => {
    if (ui.pic !== "ok" || !src) return;
    const todo = items.filter(x => !x.thumb && x.cuts.length && !untrack(() => pics[picKey(x)])); if (!todo.length) return;
    const v = document.createElement("video"), c = document.createElement("canvas"); let i = 0, off = false;
    const next = () => { if (off || i >= todo.length) return v.removeAttribute("src"); const r = todo[i].cuts[0]; v.currentTime = (r.start + r.end) / 2; };
    c.width = 96; c.height = 164; v.muted = true; v.preload = "auto"; v.onloadeddata = next; v.src = src;
    v.onseeked = () => {
      if (off) return;
      const w = Math.min(v.videoWidth, v.videoHeight * (96 / 164));
      c.getContext("2d").drawImage(v, (v.videoWidth - w) * (todo[i].item.vertical?.x ?? 0.5), 0, w, v.videoHeight, 0, 0, 96, 164);
      pics[picKey(todo[i])] = c.toDataURL("image/jpeg", 0.8); i++; next();
    };
    return () => { off = true; v.removeAttribute("src"); };
  });
</script>

<div class="list">
  <header><h1>Shorts</h1>
    <button class="tool" class:on={only.length} aria-label="Show only some" title="Show only some" onclick={filterMenu}><Icon name="filter" size={18} /></button>
    <button class="tool" aria-label="A new one from where you are" title="A new one from where you are" disabled={!V?.ready} onclick={onfresh}><Icon name="plus" size={18} /></button></header>
  <div class="rows">
    {#each shown as x (x.item.id)}{@const [cls, text] = stand(x)}{@const e = inBatch(x.item.id)}
      <button class="one" data-video={x.item.id} aria-current={x.item.id === ui.video} title={x.item.title} onclick={() => (ui.video = x.item.id)}>
        {#if x.thumb}<img src="media/thumb/{x.item.id}?v={version(x)}" alt="">{:else if pics[picKey(x)]}<img src={pics[picKey(x)]} alt="">{:else}<span class="ph"><Icon name={x.item.vertical && !x.item.vertical.off ? "phone" : "film"} /></span>{/if}
        <span><b class="say">{x.item.title}</b><small>{clock(x.length, 0)} <em class={e ? "next" : cls}>{e ? progress(e) : text}</em></small></span>
        {#if e}<i style:width="{e.fraction * 100}%"></i>{/if}</button>
    {:else}<p class="none">{items.length ? "None of this kind." : "No shorts yet."}</p>{/each}
  </div>
  <footer>{#if canAsk()}<button class="btn bare" disabled={askBusy() || !V?.ready} title="Claude looks through the recording for good ones" onclick={onfind}><Icon name="spark" size={18} />{items.length ? "Find more" : "Find some"}</button>{/if}
    {#if exporting()}<button class="btn raised bare" onclick={stop}>Stop</button>{:else if todo.length}<button class="btn next bare" disabled={(!!app.job?.running && !remaking()) || !!ui.next} onclick={() => exportThese(todo.map(x => x.item.id))}>Export {todo.length}</button>{/if}</footer>
</div>

<style>
  h1 { font: 700 25px var(--head); }
  small { color: var(--dim); font-size: 14.5px; } em { font-style: normal; } header { display: flex; align-items: center; background: none; height: auto; padding: 0; } header h1 { flex: 1; }
  .list { margin-top: 50px; min-height: 0; border-radius: 24px; background: var(--panel); display: flex; flex-direction: column; } .list header { padding: 12px 12px 8px 18px; } .list header .on { color: var(--marigold-text); }
  .rows { flex: 1; min-height: 0; overflow-y: auto; padding: 0 8px; } .one { position: relative; overflow: hidden; display: flex; gap: 14px; width: 100%; padding: 8px; border-radius: 16px; text-align: left; margin-bottom: 4px; }
  .one:hover { background: color-mix(in srgb, var(--raised) 60%, transparent); } .one[aria-current="true"] { background: var(--raised); }
  .one img, .ph { width: 48px; height: 82px; border-radius: 10px; object-fit: cover; background: var(--hover); flex: none; display: grid; place-items: center; color: var(--dim); }
  .one > span:not(.ph) { display: flex; flex-direction: column; justify-content: space-between; min-width: 0; flex: 1; padding: 1px 0 3px; }
  .one b { font-weight: 500; font-size: 16px; line-height: 1.35; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; } .one[aria-current="true"] b { font-weight: 600; }
  .one em { font-weight: 500; margin-left: 8px; } .one > i { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--marigold); } .list footer { display: flex; flex-wrap: wrap; gap: 6px; padding: 10px 12px 14px; }
  .list footer .btn { height: 42px; font-size: 16px; } .rows .none { padding: 14px 10px; color: var(--dim); }
</style>
