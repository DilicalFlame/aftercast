<script>
  // The board Shorts opens on: every video cut from the recording, by how far it is. Many are
  // picked there and changed in one step.
  import { app, api, ui, askBusy, canAsk, exporting, fail, filmOf, manyVideos, openFilm, project, stop, tab, toast } from "../core.svelte.js";
  import { hint } from "../../ui/actions.svelte.js";
  import { menu } from "../../ui/Menu.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Card from "./Card.svelte";
  import { COLUMNS, LIGHTS, STAGES, columnOf } from "./looks.js";
  import { exportThese, inBatch, remaking } from "./exports.js";
  import { drawFaces } from "./faces.svelte.js";
  import { untrack } from "svelte";
  let { short, src, onfind, onfresh } = $props();
  let items = $derived(short.items), last = null, over = $state("");
  let picks = $derived(short.chosen.filter(id => items.some(x => x.item.id === id))), first = $derived(picks.length ? filmOf(picks[0]) : null);
  let sorted = $derived(COLUMNS.map(([id, name, hint]) => ({ id, name, hint, all: items.filter(x => columnOf(x) === id) })));
  let order = $derived(sorted.flatMap(c => c.all.map(x => x.item.id)));
  let todo = $derived(items.filter(x => columnOf(x) === "ready" && !x.errors.length && !inBatch(x.item.id)));
  $effect(() => { ui.pic; src; const all = items; return untrack(() => drawFaces(all, src)); });

  const open = id => { ui.video = id; ui.board = false; };
  function pick(id, e) { // with Shift all between this one and the last that was picked
    const a = order.indexOf(last), b = order.indexOf(id);
    if (e.shiftKey && a >= 0) short.chosen = [...new Set([...picks, ...order.slice(Math.min(a, b), Math.max(a, b) + 1)])];
    else short.chosen = picks.includes(id) ? picks.filter(x => x !== id) : [...picks, id];
    last = id;
  }
  const all = (set, said) => async () => { const n = picks.length; if (await manyVideos(picks, set)) toast(`${said} for ${n}`); };
  const put = (ids, stage) => manyVideos(ids, { set: { stage: stage === "found" ? null : stage } });
  async function away(ids) {
    for (const id of ids) try { app.V = await api("api/videos", { remove: id }); } catch (e) { return fail(e); }
    toast(ids.length > 1 ? `${ids.length} taken away` : "Taken away. Its exported files are in the trash.");
  }
  const captions = e => menu(e, [["Shown", all({ set: { captions: true } }, "Captions shown")], ["Not shown", all({ set: { captions: false } }, "No captions")],
    "How they look", ...[["", "Plain"], ["box", "In a box"], ["big", "Big"], ["yellow", "Yellow"]].map(([v, n]) => [n, all({ set: { captions: true, caption_skin: v || null } }, n)]),
    "The word said", ...LIGHTS.map(([v, n]) => [n, all({ set: { captions: true, caption_highlight: v || null } }, n)])], { under: e.currentTarget });
  const TINTS = [["As recorded", null], ["Brighter", { brightness: 1.12 }], ["More contrast", { contrast: 1.15 }], ["Richer colours", { saturation: 1.25, contrast: 1.05 }], ["Softer colours", { saturation: 0.8 }], ["Black and white", { saturation: 0 }]];
  const tints = e => menu(e, [...TINTS.map(([n, g]) => [n, all({ set: { grade: g } }, n)]), ...(first?.item.grade ? [null, ["As the first one you picked", all({ set: { grade: $state.snapshot(first.item.grade) } }, "The same colours")]] : [])], { under: e.currentTarget });
  const sounds = e => menu(e, [["As loud as YouTube plays (-14)", all({ loudness: -14 }, "One loudness")], ["As loud as podcasts (-16)", all({ loudness: -16 }, "One loudness")], ["As recorded", all({ loudness: null }, "As recorded")]], { under: e.currentTarget });
  const frames = e => menu(e, [["A part of the picture", all({ set: { vertical: { off: false, fit: false, plain: true } } }, "A part shows")], ["All of it, small", all({ set: { vertical: { off: false, fit: true, plain: true } } }, "All of it shows")], ["Wide", all({ set: { vertical: { off: true } } }, "Wide")],
    ...(first?.item.vertical ? [null, ["As the first one you picked", all({ set: { vertical: { plain: false, off: false, fit: false, layers: [], ...$state.snapshot(first.item.vertical) } } }, "Framed the same")]] : [])], { under: e.currentTarget });
  const stages = e => menu(e, STAGES.map(([v, n]) => [n, () => put(picks, v || "found")]), { under: e.currentTarget });
  function more(e, x) {
    const id = x.item.id, out = how => api("api/out", { what: id, open: how }).catch(fail);
    menu(e, [["Open", () => open(id)], ["On the timeline", () => openFilm(id), { icon: "film" }], ["In a tab of its own", () => tab.go(`editor/${encodeURIComponent(project)}?film=${id}`)], null,
      ...(x.state === "exported" ? [] : STAGES.map(([v, n]) => [n, () => put([id], v || "found"), { on: (x.item.stage ?? "") === v }])), null,
      ["Make a copy", async () => { try { app.V = await api("api/timelines", { of: id }); } catch (err) { fail(err); } }], ...(x.file ? [["Play the exported one", () => out("play")], ["Show the file", () => out("folder")]] : []), null, ["Take it away", () => away([id]), { bad: true }]]);
  }
</script>

<div class="board">
  <div class="top">
    {#if canAsk()}<button class="btn" disabled={askBusy() || !app.V?.ready} title="Claude looks through the recording for good ones" onclick={onfind}><Icon name="spark" size={18} />Find more</button>{/if}
    <button class="btn" title="From where you are in the recording" onclick={onfresh}><Icon name="plus" size={18} />New</button>
    {#if exporting()}<button class="btn raised bare" onclick={stop}>Stop the export</button>{:else}<button class="btn next bare" disabled={!todo.length || (!!app.job?.running && !remaking()) || !!ui.next} title="Every one that is ready" onclick={() => exportThese(todo.map(x => x.item.id))}>Export {todo.length || ""} ready</button>{/if}
  </div>
  <div class="cols">
    {#each sorted as c (c.id)}
      <section class:over={over === c.id} aria-label={c.name} ondragover={e => { if (c.id !== "out" && e.dataTransfer.types.includes("application/x-short")) { e.preventDefault(); over = c.id; } }} ondragleave={e => { if (!e.currentTarget.contains(e.relatedTarget)) over = ""; }}
        ondrop={e => { over = ""; const ids = JSON.parse(e.dataTransfer.getData("application/x-short") || "[]"); if (ids.length) { e.preventDefault(); put(ids, c.id); } }}>
        <h2>{c.name}<small>{c.all.length}</small></h2>
        <div class="cards">
          {#each c.all as x (x.item.id)}{@const id = x.item.id}
            <Card {x} {src} picked={picks.includes(id)} some={picks.length > 0} onopen={() => open(id)} onpick={e => pick(id, e)} onmenu={e => more(e, x)}
              ondragstart={e => { e.dataTransfer.setData("application/x-short", JSON.stringify(picks.includes(id) ? picks : [id])); e.dataTransfer.effectAllowed = "move"; }} />
          {:else}<p>{c.hint}</p>{/each}
        </div>
      </section>
    {/each}
  </div>
  {#if picks.length}
    <div class="many" role="toolbar" aria-label="For all that are picked">
      <b>{picks.length} picked</b>
      <button class="btn" onclick={captions}><Icon name="cc" size={18} />Captions</button><button class="btn" disabled={!app.V?.picture} onclick={tints}><Icon name="sun" size={18} />Colours</button><button class="btn" onclick={sounds}><Icon name="vol" size={18} />Sound</button><button class="btn" onclick={frames}><Icon name="phone" size={18} />Frame</button><button class="btn" onclick={stages}><Icon name="check" size={18} />Move to</button>
      <button class="btn" onclick={() => { const ids = picks; short.chosen = []; away(ids); }}><Icon name="trash" size={18} />Take away</button>
      <button class="btn next bare" disabled={(!!app.job?.running && !remaking()) || !!ui.next} onclick={() => exportThese($state.snapshot(picks))}>Export</button>
      <button class="tool" title="Let go of them{hint("let-go")}" aria-label="Let go of them" onclick={() => (short.chosen = [])}><Icon name="close" size={18} /></button>
    </div>
  {/if}
</div>

<style>
  .board { position: absolute; inset: 0; display: grid; grid-template-rows: 44px minmax(0, 1fr); gap: 8px; padding: 12px; }
  .top { display: flex; justify-content: flex-end; align-items: center; gap: 6px; margin-left: 420px; } .top .btn { height: 40px; }
  .cols { min-height: 0; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }
  section { min-height: 0; display: flex; flex-direction: column; border-radius: 24px; background: var(--panel); outline: 2px solid transparent; } .over { outline-color: var(--marigold); }
  h2 { font: 700 20px var(--head); padding: 14px 18px 8px; display: flex; align-items: baseline; gap: 8px; } h2 small { color: var(--dim); font: 500 15px var(--ui); }
  .cards { flex: 1; min-height: 0; overflow-y: auto; padding: 4px 14px 90px; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); align-content: start; gap: 14px 12px; } p { grid-column: span 2; color: var(--dim); padding: 2px 4px; }
  .many { position: absolute; left: 50%; bottom: 28px; translate: -50% 0; display: flex; align-items: center; gap: 2px; padding: 8px 10px 8px 20px; border-radius: 22px; background: var(--raised); box-shadow: 0 14px 44px #0008; } .many b { margin-right: 10px; white-space: nowrap; }
  .many .btn { padding: 0 13px; } .many .btn:hover:not(.next) { background: var(--hover); } .many .next { margin: 0 4px 0 8px; }
</style>
