<script>
  // The right side of a short: its layers, captions and keys, its title, its export, and Claude.
  import { app, ui, api, fail, toast, short as asKind, canAsk, saveSeq, openFilm } from "../core.svelte.js";
  import { copy as seqCopy } from "../seq.svelte.js";
  import { menu } from "../../ui/Menu.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Choose from "../../ui/Choose.svelte";
  import Switch from "../../ui/Switch.svelte";
  import Side from "../../ui/Side.svelte";
  import Chat from "../Chat.svelte";
  import Layers from "./Layers.svelte";
  import Captions from "./Captions.svelte";
  import { SIZES, KSKINS, CORNERS } from "./looks.js";
  import { batching, remaking, inBatch, progress, exportThese } from "./exports.js";
  // side: the open part.
  let { short, play, frame, side = $bindable() } = $props();
  const SIDES = [["layers", "layers", "Layers"], ["captions", "cc", "Captions"], ["keys", "keys", "Keys pressed"], ["about", "note", "Title and details"], ["export", "up", "Size and export"], ["chat", "spark", "Claude"]].map(([id, icon, label]) => ({ id, icon, label }));
  let sel = $derived(short.sel), up = $derived(frame.up), P = $derived(app.P);
  const about = () => (sel ? { id: sel.item.id, at: +play.pos.toFixed(1), source: +play.source.toFixed(2), layer: frame.layers?.[frame.ly]?.name || undefined } : null); // for Claude: what is open here
  const setSeq = patch => saveSeq({ ...seqCopy(), ...patch });
  let mineOut = $derived(sel && inBatch(sel.item.id));
  let burn = $state.raw(null);
  $effect(() => {
    const id = sel?.item.id; JSON.stringify(sel?.cuts); P.chunks;
    if (!id) { burn = null; return; }
    let live = true;
    api("api/videos/burned?id=" + encodeURIComponent(id)).then(b => { if (live) burn = b; }, () => {});
    return () => { live = false; };
  });
  const out = how => api("api/out", { what: sel.item.id, open: how }).catch(fail);
  function more(e) {
    menu(e, [["On the timeline", () => openFilm(sel.item.id)], ["Make a copy", () => short.copy()], ...(sel.file ? [["Show the file", () => out("folder")]] : []), ...(canAsk() ? [["Ask Claude about it", () => (side = "chat")]] : []), null, ["Take it away", remove, { bad: true }]], { under: e.currentTarget });
  }
  async function remove() { try { app.V = await api("api/videos", { remove: sel.item.id }); toast("Taken away. Its exported files are in the trash."); } catch (e) { fail(e); } }
</script>

<Side name="shorts" label="What this one is made of" bind:at={side} tabs={SIDES.map(t => (t.id === "chat" ? { ...t, dot: app.claude?.running } : t))}>
  {#snippet part(id)}
    {@const it = sel.item}
    {#if id === "chat"}<Chat {about} how={play.clocks} />
    {:else}<div class="box">
      {#if id === "layers"}
      {#if frame.layered}<Layers {it} {frame} />
      {:else}
        <header><h2>Frame</h2></header>
        <p class="note">{up ? "One picture fills the frame. Choose Layers over the picture to put parts of it in places of their own: the screen above and you below, say." : "The whole picture shows, lying down."}</p>
      {/if}
      {:else if id === "captions"}
      <Captions {it} {short} {frame} {burn} />
      {:else if id === "keys"}
      {#if burn?.keys.length}
        <header><h2>Keys pressed</h2><Switch hidden label="Keys pressed" on={!!it.keys_overlay} set={v => short.save({ keys_overlay: v })} /></header>
        {#if it.keys_overlay}
          <div class="set"><span>Look</span><Choose label="Look" value={it.keys_skin ?? "boxed"} options={KSKINS} pick={v => short.save({ keys_skin: v === "boxed" ? undefined : v })} /></div>
          <div class="set"><span>Place</span><div class="corners">{#each CORNERS as c}<button aria-pressed={(it.keys_place ?? "bottom-left") === c} aria-label={c} title={c.replace("-", " ")} onclick={() => short.save({ keys_place: c === "bottom-left" ? undefined : c, keys_tune: it.keys_tune && { ...it.keys_tune, at: undefined } })}></button>{/each}</div></div>
        {/if}
      {:else}<header><h2>Keys pressed</h2></header><p class="note">No keys were pressed in this one, or none were kept.</p>{/if}
      {:else if id === "about"}
      <header><h2>About this {it.kind === "topic" ? "video" : it.kind}</h2><button class="tool" aria-label="More to do with it" aria-haspopup="menu" onclick={more}><Icon name="more" size={18} /></button></header>
      <input class="txt say" type="text" aria-label="Title" value={it.title} maxlength="100" onchange={e => short.save({ title: e.target.value })}>
      <textarea class="txt say" rows="3" aria-label="Text under it" placeholder="Hashtags and text under it" value={it.description ?? ""} onchange={e => short.save({ description: e.target.value || undefined })}></textarea>
      <input class="txt say" type="text" aria-label="Tags" placeholder="Tags, with commas between" value={it.tags?.join(", ") ?? ""} onchange={e => short.save({ tags: e.target.value.split(",").map(t => t.trim()).filter(Boolean) })}>
      <input class="txt say" type="text" aria-label="Note" placeholder="A note for yourself" value={it.notes ?? ""} onchange={e => short.save({ notes: e.target.value || undefined })}>
      <div class="set"><span>It is a</span><Choose label="It is a" value={it.kind} options={[["short", "Short"], ["clip", "Clip"], ["topic", "Video on a topic"]]} pick={k => short.save(asKind({ ...it, kind: k }))} /></div>
      {#if it.evidence?.length}<details><summary>Why it was picked</summary><ul>{#each it.evidence as e}<li>{e}</li>{/each}</ul></details>{/if}
      {:else}
      <header><h2>Export</h2></header>
      <div class="set"><span>Size</span>{#if up}<b>1080 by 1920</b>{:else}<Choose label="Size" value={app.Q.seq.size.join("x")} options={SIZES.some(([v]) => v === app.Q.seq.size.join("x")) ? SIZES : [[app.Q.seq.size.join("x"), app.Q.seq.size.join(" by ")], ...SIZES]} pick={v => setSeq({ size: v.split("x").map(Number) })} />{/if}</div>
      <div class="set"><span title="For every export of this project">Frames a second</span><Choose label="Frames a second" value={app.Q.seq.fps} options={[...new Set([24, 25, 30, 50, 60, app.Q.seq.fps])].sort((a, b) => a - b).map(f => [f, String(f)])} pick={v => setSeq({ fps: v })} /></div>
      {#if sel.file}<div class="made"><b>{sel.state === "exported" ? "It is exported" : "An older one is exported"}</b><button class="btn small" onclick={() => out("play")}><Icon name="play" size={16} />Play it</button><button class="btn small" onclick={() => out("folder")}>Show the file</button></div>{/if}
      {/if}
    </div>{/if}
  {/snippet}
  {#snippet foot(id)}{#if id !== "chat"}<footer class="foot"><button class="btn raised bare" title="Edit it with all that Video has: the timeline, pictures, sounds, titles" onclick={() => openFilm(sel.item.id)}>Timeline</button><button class="btn next bare" disabled={(!!app.job?.running && !remaking() && !batching()) || !!mineOut || !!sel.errors.length || !!ui.next} title={sel.errors[0] ?? null} onclick={() => exportThese([sel.item.id])}>{mineOut ? progress(mineOut) : "Export"}</button></footer>{/if}{/snippet}
</Side>

<style>
  .foot { flex: none; padding: 10px 14px 14px; } .foot { display: flex; gap: 8px; } .foot .btn { flex: 1; justify-content: center; } .note { color: var(--dim); font-size: 15px; }
  /* Layers and Captions are in the box too, so what is said of its parts reaches into them. */
  .box { flex: 1; min-height: 0; overflow-y: auto; padding: 14px 16px 18px; display: flex; flex-direction: column; gap: 4px; } .box > :global(*) { flex: none; }
  .box :global(header) { display: flex; align-items: center; background: none; height: auto; min-height: 40px; padding: 0; } .box :global(h2) { flex: 1; font: 700 20px var(--head); } .box :global(header:not(:first-child)) { margin-top: 14px; }
  .box .txt { margin-bottom: 6px; } .box > :global(.set) { min-height: 38px; }
  .corners { display: grid; grid-template-columns: repeat(3, 20px); gap: 4px; } .corners button { height: 15px; min-height: 0; border-radius: 4px; background: var(--hover); } .corners [aria-pressed="true"] { background: var(--marigold); }
  details { color: var(--dim); margin-top: 6px; } summary { cursor: pointer; font-weight: 500; } details ul { margin: 6px 0; padding-left: 18px; }
  .made { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; padding: 14px; border-radius: 18px; background: var(--moss); color: var(--on-moss); } .made b { width: 100%; font: 700 17px var(--head); }
  .made .btn { background: var(--on-moss); color: var(--moss); }
</style>
