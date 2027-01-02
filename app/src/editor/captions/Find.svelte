<script>
  // Words looked for in all of the project, listed by what they are in, and written another way.
  import Dialog from "../../ui/Dialog.svelte";
  import Switch from "../../ui/Switch.svelte";
  import { api, app, clock, fail, load, loadVideos, openPanel, reveal, seekTo, select, toEdit, ui } from "../core.svelte.js";
  import { clipById, showClip } from "../seq.svelte.js";
  import { KINDS, replace } from "../captions.svelte.js";
  let what = $state(""), to = $state(""), whole = $state(true), found = $state.raw([]), off = $state({}), busy = $state(false), asked = 0;
  const close = () => (ui.finding = false);
  async function look() {
    const me = ++asked; if (!what.trim()) return (found = []);
    const got = await api("api/find", { what, whole }).catch(e => { fail(e); return null; });
    if (me === asked && got) found = got.found;
  }
  let wait;
  const soon = () => { clearTimeout(wait); wait = setTimeout(look, 160); };
  let groups = $derived(Object.keys(KINDS).map(k => [k, found.filter(f => f.at === k)]).filter(g => g[1].length));
  let chosen = $derived(found.filter(f => !off[f.at]));
  async function write(list) {
    busy = true; await replace({ what, to, whole, only: list.map(f => f.key) }, async () => { await load(); await loadVideos(); }); busy = false; look();
  }
  function go(f) {
    if (f.t == null && f.at !== "description") return;
    if (f.at === "description") { openPanel("chapters"); return close(); }
    seekTo(f.t); if (f.at === "line") { openPanel("words"); select(+f.id); reveal(+f.id, true); } else if (f.at === "marker") openPanel("markers"); else if (f.film === ui.film && clipById(f.id)) showClip(f.id);
    close();
  }
  const film = f => (f.film === "full" ? "" : app.V?.items.find(x => x.item.id === f.film)?.item.title ?? "");
</script>

<Dialog width={680} label="Find and replace" {close}>
  <div class="box">
    <h2>Find and replace</h2>
    <!-- svelte-ignore a11y_autofocus -->
    <div class="ask"><input class="txt say" autofocus placeholder="Find" aria-label="Find" bind:value={what} oninput={soon}><input class="txt say" placeholder="Write in its place" aria-label="Write in its place" bind:value={to}></div>
    <Switch label="Whole words" title="Not inside other words" on={whole} set={v => { whole = v; look(); }} />
    <div class="list">
      {#each groups as [k, list] (k)}
        <label class="ghead"><input type="checkbox" checked={!off[k]} onchange={e => (off[k] = !e.target.checked)}>{KINDS[k]}<small>{list.length}</small></label>
        {#each list as f (f.key)}<div class="it" class:off={off[k]}>
          <button class="go say" title={[film(f), "Go there"].filter(Boolean).join("\n")} onclick={() => go(f)}><time>{f.t == null ? "" : clock(toEdit(f.t), 0)}</time><span>{f.before.slice(-26)}<b>{f.found}</b>{f.after}</span></button>
          <button class="quiet" disabled={busy || !to} onclick={() => write([f])}>Replace</button></div>{/each}
      {:else}<p class="none">{what.trim() ? "It is nowhere in this project." : "What is said, captions, titles, markers, names and descriptions."}</p>{/each}
    </div>
    <footer><span class="dim">{found.length ? `${chosen.length} of ${found.length}` : ""}</span><button class="btn next" disabled={busy || !chosen.length || !to} onclick={() => write(chosen)}>Replace {chosen.length || "all"}</button></footer>
  </div>
</Dialog>

<style>
  .box { padding: 24px; display: grid; gap: 12px; } h2 { margin: 0; font: 700 22px var(--head); } .ask { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; } .ask .txt { height: 42px; }
  .list { height: 380px; overflow-y: auto; margin: 0 -10px; padding: 0 10px; } .ghead { display: flex; align-items: center; gap: 8px; cursor: pointer; } .ghead input { accent-color: var(--marigold); width: 16px; height: 16px; }
  .it { display: flex; align-items: center; gap: 6px; border-radius: 11px; } .it:hover { background: var(--raised); } .off { opacity: .45; }
  .go { flex: 1; min-width: 0; display: grid; grid-template-columns: 46px 1fr; text-align: left; padding: 7px 8px; } .go span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .go b { color: var(--marigold-text); font-weight: 700; } time { color: var(--dim); font-variant-numeric: tabular-nums; }
  .none { color: var(--dim); padding: 20px 0; text-align: center; } footer { display: flex; align-items: center; justify-content: space-between; } .dim { color: var(--dim); }
</style>
