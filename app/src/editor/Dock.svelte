<script>
  // The rail at the left edge, and beside it the panel that is open. The open one clicked
  // again folds away. A panel's name is dragged along the rail to move it, and right click
  // hides it. The panel's edge is dragged to size it.
  import { app, ui, dock, PANELS, openPanel, movePanel, setDock, panelShown } from "./core.svelte.js";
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
  import Chapters from "./Chapters.svelte";
  import Pictures from "./Pictures.svelte";
  import Chat from "./Chat.svelte";
  import History from "./History.svelte";

  const VIEW = { add: Add, words: Words, review: Review, pauses: Pauses, spelling: Spelling, board: Board, layers: Layers, chapters: Chapters, pictures: Pictures, assistant: Chat, history: History };
  const ICON = { add: "plus", words: "text", review: "check", pauses: "pause", spelling: "spell", board: "board", layers: "layers", chapters: "list", pictures: "pic", assistant: "spark", history: "clock" };
  let { room, tall = $bindable(false) } = $props(); // the height above the timeline; with too little of it, the rail goes down beside the timeline
  let P = $derived(app.P);
  let dot = $derived({ review: P.items.length, assistant: app.job?.running && app.job.kind === "assistant" }); // what waits there
  let sound = $derived(soundOnly()); // sound alone has no board or layers yet, and is offered pictures
  const other = id => (sound ? ["board", "layers"] : ["pictures"]).includes(id);
  let rail = $derived(dock.order.filter(id => !dock.hidden.includes(id) && !other(id)));
  $effect(() => { tall = room > 0 && (rail.length + (dock.hidden.length ? 1 : 0)) * 48 > room - 72; });
  $effect(() => { if (other(dock.at)) openPanel(sound ? "pictures" : "words"); });

  let held = $state(""), over = $state("");
  const drop = before => e => { e.preventDefault(); if (held && held !== before) movePanel(held, before); held = over = ""; };
  const hide = (e, id) => { e.preventDefault(); e.stopPropagation(); menu(e, [["Hide it", () => setDock({ hidden: [...dock.hidden, id], open: dock.open && dock.at !== id })], "-", ["All of them, as at first", () => setDock({ order: Object.keys(PANELS), hidden: [], width: 434, open: true })]]); };

  let side = $state();
  function widen(e) {
    const el = e.currentTarget; el.setPointerCapture(e.pointerId);
    const move = ev => { dock.width = Math.round(Math.max(330, Math.min(innerWidth * 0.55, ev.clientX - side.getBoundingClientRect().left))); };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", () => { el.removeEventListener("pointermove", move); setDock({}); }, { once: true });
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dock" class:sound class:tall ondragend={() => (held = over = "")}>
  <nav aria-label="Panels">
    {#each rail as id (id)}
      <button class:on={panelShown(id)} class:before={over === id} draggable="true" data-tab={id} aria-pressed={panelShown(id)}
        onclick={() => (panelShown(id) ? setDock({ open: false }) : openPanel(id))} oncontextmenu={e => hide(e, id)}
        ondragstart={e => { held = id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", id); }}
        ondragover={e => { if (held) { e.preventDefault(); over = id; } }} ondrop={drop(id)}>
        <Icon name={ICON[id]} size={20} />{#if dot[id]}<i></i>{/if}<span>{PANELS[id]}</span>
      </button>
    {/each}
    {#if dock.hidden.length}<button title="Panels put away" onclick={e => menu(e, dock.hidden.map(id => [PANELS[id], () => openPanel(id)]))}><Icon name="more" size={20} /><span>More</span></button>{/if}
  </nav>
  {#if dock.open}
    <aside bind:this={side} data-panel={dock.at} aria-label={PANELS[dock.at]}>
      {#if ui.view === "edit"}{#key dock.at}{@const Panel = VIEW[dock.at]}<Panel />{/key}{/if}
      <div class="edge" title="Drag to size it" onpointerdown={widen}></div>
    </aside>
  {/if}
</div>

<style>
  .dock { min-height: 0; padding-top: 48px; display: flex; gap: 6px; }
  nav { width: 68px; margin-left: 2px; flex: none; display: flex; flex-direction: column; gap: 2px; overflow-y: auto; scrollbar-width: none; }
  nav button { position: relative; width: 68px; flex: none; height: 46px; border-radius: 14px; display: grid; place-content: center; justify-items: center; gap: 1px; color: var(--dim); }
  nav button:hover { color: var(--text); background: color-mix(in srgb, var(--raised) 50%, transparent); }
  nav .on { background: var(--raised) !important; color: var(--text); } nav .on span { font-weight: 600; }
  nav span { font-size: 13px; font-weight: 500; line-height: 1.2; }
  nav i { position: absolute; right: 15px; top: 4px; width: 8px; height: 8px; border-radius: 50%; background: var(--marigold); }
  nav .before::before { content: ""; position: absolute; left: 10px; right: 10px; top: -1px; height: 2px; background: var(--marigold); }
  aside { position: relative; flex: 1; min-width: 0; background: var(--panel); border-radius: 24px; padding: 12px 0 0; display: flex; flex-direction: column; overflow: hidden; }
  .edge { position: absolute; right: 0; top: 0; bottom: 0; width: 6px; cursor: ew-resize; touch-action: none; }
  .tall nav { position: absolute; z-index: 5; height: calc(100vh - 68px); } .tall aside { margin-left: 76px; } .tall.sound aside { margin-left: 0; }
  .sound { display: contents; } .sound nav { grid-area: nav; margin-top: 48px; } .sound aside { grid-area: side; margin-top: 48px; }
</style>
