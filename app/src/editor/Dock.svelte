<script>
  // The rail at the left edge, and beside it the panel that is open. The open one clicked
  // again folds away. A panel's name is dragged along the rail to move it, and right click
  // hides it.
  import { app, ui, dock, PANELS, openPanel, movePanel, setDock, panelShown, exporting } from "./core.svelte.js";
  import { soundOnly } from "./seq.svelte.js";
  import { menu } from "./pop.js";
  import Icon from "../ui/Icon.svelte";
  import Add from "./Add.svelte";
  import Words from "./Words.svelte";
  import Review from "./Review.svelte";
  import Pauses from "./Pauses.svelte";
  import Spelling from "./Spelling.svelte";
  import Board from "./Board.svelte";
  import Layers from "./Layers.svelte";
  import Markers from "./Markers.svelte";
  import Chapters from "./Chapters.svelte";
  import Pictures from "./Pictures.svelte";
  import Chat from "./Chat.svelte";
  import Export from "./Export.svelte";
  import History from "./History.svelte";

  const VIEW = { add: Add, words: Words, review: Review, pauses: Pauses, spelling: Spelling, board: Board, layers: Layers, markers: Markers, chapters: Chapters, pictures: Pictures, assistant: Chat, history: History, export: Export };
  const ICON = { add: "plus", words: "text", review: "check", pauses: "pause", spelling: "spell", board: "board", layers: "layers", markers: "flag", chapters: "list", pictures: "pic", assistant: "spark", history: "clock", export: "up" };
  let { reset } = $props(); // the panel's first size again
  let P = $derived(app.P);
  let dot = $derived({ review: P.items.length, assistant: app.claude?.running }); // what waits there
  let sound = $derived(soundOnly()); // sound alone has no board or layers yet, and is offered pictures
  const other = id => (sound ? ["board", "layers"] : ["pictures"]).includes(id) || (ui.film !== "full" && ["board", "chapters"].includes(id)); // those are of the whole video
  let rail = $derived(dock.order.filter(id => !dock.hidden.includes(id) && !other(id)));
  $effect(() => { if (other(dock.at)) openPanel(sound ? "pictures" : "words"); });

  let held = $state(""), over = $state("");
  const drop = before => e => { e.preventDefault(); if (held && held !== before) movePanel(held, before); held = over = ""; };
  const hide = (e, id) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Hide it", () => setDock({ hidden: [...dock.hidden, id], open: dock.open && dock.at !== id })], "-", ["All of them, as at first", () => { setDock({ order: Object.keys(PANELS), hidden: [], open: true }); reset(); }]]); };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dock" class:sound ondragend={() => (held = over = "")}>
  <nav aria-label="Panels">
    {#each rail as id (id)}
      <button class:on={panelShown(id)} class:before={over === id} draggable="true" data-tab={id} aria-pressed={panelShown(id)}
        onclick={() => (panelShown(id) ? setDock({ open: false }) : openPanel(id))} oncontextmenu={e => hide(e, id)}
        ondragstart={e => { held = id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", id); }}
        ondragover={e => { if (held) { e.preventDefault(); over = id; } }} ondrop={drop(id)}>
        <Icon name={ICON[id]} size={21} />{#if dot[id]}<i></i>{/if}<span>{id === "export" && exporting() ? Math.round((app.job.fraction || 0) * 100) + "%" : PANELS[id]}</span>
      </button>
    {/each}
    {#if dock.hidden.length}<button title="Panels put away" onclick={e => menu(e, dock.hidden.map(id => [PANELS[id], () => openPanel(id)]))}><Icon name="more" size={21} /><span>More</span></button>{/if}
  </nav>
  {#if dock.open}
    <aside data-panel={dock.at} aria-label={PANELS[dock.at]}>
      {#if ui.view === "edit" && (app.Q || dock.at !== "export")}{#key dock.at}{@const Panel = VIEW[dock.at]}<Panel />{/key}{/if}
    </aside>
  {/if}
</div>

<style>
  .dock { min-height: 0; padding-top: 48px; display: flex; gap: 6px; }
  /* The rail goes the whole way down, beside the timeline too. In a short window its buttons are lower. */
  nav { position: absolute; z-index: 5; width: 68px; height: calc(100vh - 68px); margin-left: 2px; display: flex; flex-direction: column; align-items: center; gap: min(6px, .6vh); overflow-y: auto; scrollbar-width: none; }
  nav button { position: relative; width: 64px; flex: 0 1 54px; min-height: 36px; border-radius: 16px; display: grid; place-content: center; justify-items: center; gap: 2px; color: var(--dim); }
  nav button:hover { color: var(--text); background: color-mix(in srgb, var(--raised) 50%, transparent); }
  nav .on { background: var(--raised) !important; color: var(--text); } nav .on span { font-weight: 600; }
  nav span { font-size: 12.5px; font-weight: 500; line-height: 1.2; }
  nav i { position: absolute; right: 15px; top: 7px; width: 8px; height: 8px; border-radius: 50%; background: var(--marigold); }
  nav .before::before { content: ""; position: absolute; left: 10px; right: 10px; top: -1px; height: 2px; background: var(--marigold); }
  aside { position: relative; flex: 1; min-width: 0; margin-left: 76px; background: var(--panel); border-radius: 24px; padding: 12px 0 0; display: flex; flex-direction: column; overflow: hidden; }
  .sound { display: contents; } .sound nav { margin: 48px 0 0 10px; } .sound aside { grid-area: side; margin: 48px 0 0; }
</style>
