<script>
  // The name of the timeline that is open, over it: a click lists them all, with Ctrl one of
  // them opens in a tab of its own.
  import { api, app, ui, clock, fail, filmOf, keepVideo, openFilm, project, tab, toast } from "./core.svelte.js";
  import { menu } from "../ui/Menu.svelte";
  import Icon from "../ui/Icon.svelte";
  import Rename from "../ui/Rename.svelte";
  let naming = $state(false);
  let whole = $derived(ui.film === "full"), open = $derived(filmOf(ui.film)?.item);
  const named = x => (x.item.kind === "full" ? app.P.title || "The whole video" : x.item.title);
  let name = $derived(whole || !open ? app.P?.title || "The whole video" : open.title);
  const go = id => () => (window.event?.ctrlKey ? tab.go(`editor/${encodeURIComponent(project)}?film=${id}`) : openFilm(id));
  async function make(what) {
    try { app.V = await api("api/timelines", what); openFilm(app.V.made); } catch (e) { fail(e); }
  }
  async function remove() {
    const id = ui.film; openFilm("full");
    try { app.V = await api("api/videos", { remove: id }); toast("Taken away. Undo brings its timeline back."); } catch (e) { fail(e); }
  }
  const list = e => menu(e, [
    ...(app.V?.items ?? []).map(x => [named(x), go(x.item.id), { icon: x.item.vertical && !x.item.vertical.off ? "phone" : "film", key: clock(x.length, 0), on: x.item.id === ui.film }]),
    null,
    ["New, wide", () => make({ new: "Untitled" }), { icon: "plus" }], ["New, upright", () => make({ new: "Untitled", upright: true }), { icon: "plus" }],
    ["A copy of this one", () => make({ of: ui.film }), { icon: "copy" }],
    ...(whole ? [] : [["Rename", () => (naming = true), { icon: "text" }], null, ["Take it away", remove, { icon: "trash", bad: true }]]),
  ], { under: e.currentTarget });
</script>

{#if naming && open}<div class="name"><Rename value={open.title} done={t => { naming = false; if (t) keepVideo({ ...open, title: t }); }} /></div>
{:else}<button class="name" aria-haspopup="menu" title="{name}. Its timelines: with Ctrl, one opens in a tab of its own" onclick={list}><Icon name={whole ? "film" : "phone"} size={17} /><span>{name}</span><Icon name="down" size={15} /></button>{/if}

<style>
  .name { width: 168px; flex: none; height: 42px; padding: 0 12px; border-radius: 13px; background: var(--panel); display: flex; align-items: center; gap: 8px; font-weight: 600; font-size: 14.5px; }
  button:hover { background: var(--raised); } span { flex: 1; min-width: 0; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .name :global(svg) { color: var(--dim); flex: none; }
</style>
