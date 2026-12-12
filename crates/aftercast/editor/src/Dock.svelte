<script>
  // The panels, as Canva keeps its side panel: a rail of icons at the left edge, and beside
  // it a drawer with the open panel, the whole height of the page. The open icon clicked again
  // closes the drawer. An icon is dragged along the rail to reorder; right click puts a panel
  // under the first, in the same drawer, or hides it. The drawer's edge is dragged to resize.
  import { app, ui, dock, PANELS, openPanel, movePanel, setDock, rowOfPanel } from "./core.svelte.js";
  import { menu } from "./pop.js";
  import Review from "./Review.svelte";
  import Pauses from "./Pauses.svelte";
  import Spelling from "./Spelling.svelte";
  import History from "./History.svelte";
  import Chat from "./Chat.svelte";
  import Chapters from "./Chapters.svelte";
  import Description from "./Description.svelte";
  import Board from "./Board.svelte";

  const VIEW = { board: Board, review: Review, pauses: Pauses, spelling: Spelling, history: History, assistant: Chat, chapters: Chapters, description: Description };
  const ICON = {
    board: "M3 5h7v6H3zM14 5h7v6h-7zM3 14h7v6H3zM14 14h7v6h-7z",
    review: "M4 12l5 5L20 6",
    pauses: "M8 5v14M16 5v14",
    spelling: "M3 19l5-14 5 14M5 14h6M15 15l2.5 2.5L22 12",
    history: "M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4M12 8v4l3 2",
    assistant: "M12 3l2 6.5 6.5 2.5-6.5 2.5L12 21l-2-6.5L3.5 12 10 9.5z",
    chapters: "M9 6h11M9 12h11M9 18h11M4 6h1M4 12h1M4 18h1",
    description: "M5 3h14v18H5zM8 8h8M8 12h8M8 16h5",
  };
  let P = $derived(app.P);
  let counts = $derived({
    board: app.Q?.board?.scenes?.length || "", review: P.items.length, history: P.ops.length, spelling: P.spells.filter(f => !f.to).length,
    pauses: P.pauses.max_s == null ? "" : P.pz.filter(g => g.quiet - P.pauses.max_s >= 0.1).length,
  });
  let rail = $derived([...dock.top, ...dock.bottom]);
  let shown = $derived([dock.at.top, dock.bottom.length ? dock.at.bottom : ""].filter(Boolean));
  // Code elsewhere asks for a panel by name (ui.tab): it opens wherever it lives.
  $effect(() => { const id = ui.tab; if (id && !shown.includes(id)) openPanel(id); });
  function press(id) {
    if (dock.open && shown.includes(id) && rowOfPanel(id) === "top") return setDock({ open: false });
    openPanel(id);
  }

  /* ---- reordering on the rail ---- */
  let held = $state(""), over = $state("");
  const drop = before => e => { e.preventDefault(); if (held && held !== before) movePanel(held, rowOfPanel(before), before); held = over = ""; };

  function iconMenu(e, id) {
    e.preventDefault(); e.stopPropagation();
    const row = rowOfPanel(id);
    menu(e, [
      [row === "top" ? "Show it under the open panel" : "Show it on its own", () => movePanel(id, row === "top" ? "bottom" : "top")],
      ["Hide", () => movePanel(id, "hidden")],
      "-", ["Panels as they were at first", () => setDock({ top: Object.keys(PANELS), bottom: [], hidden: [], width: 380, split: 0.55, open: true })],
    ]);
  }
  function more(e) { menu(e, Object.entries(PANELS).filter(([id]) => rowOfPanel(id) === "hidden").map(([id, name]) => [name, () => openPanel(id)])); }

  /* ---- sizes ---- */
  let side = $state();
  function widen(e) {
    e.currentTarget.setPointerCapture(e.pointerId);
    const move = ev => { const r = side.getBoundingClientRect(); dock.width = Math.round(Math.max(280, Math.min(innerWidth * 0.5, ev.clientX - r.left))); };
    const el = e.currentTarget, done = () => { el.removeEventListener("pointermove", move); setDock({}); };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", done, { once: true });
  }
  function divide(e) {
    e.currentTarget.setPointerCapture(e.pointerId);
    const r = side.getBoundingClientRect();
    const move = ev => { dock.split = Math.max(0.15, Math.min(0.85, (ev.clientY - r.top) / r.height)); };
    const el = e.currentTarget, done = () => { el.removeEventListener("pointermove", move); setDock({}); };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", done, { once: true });
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<nav class="rail" aria-label="Panels" ondragend={() => (held = over = "")}>
  {#each rail as id (id)}
    <button class:on={dock.open && shown.includes(id)} class:under={rowOfPanel(id) === "bottom"} class:before={over === id} draggable="true" data-tab={id}
      title="{PANELS[id]}{rowOfPanel(id) === 'bottom' ? ' (under the open panel)' : ''}" aria-pressed={dock.open && shown.includes(id)}
      onclick={() => press(id)} oncontextmenu={e => iconMenu(e, id)}
      ondragstart={e => { held = id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", id); }}
      ondragover={e => { if (held) { e.preventDefault(); over = id; } }} ondrop={drop(id)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d={ICON[id]} /></svg>
      <span>{PANELS[id]}</span>
      {#if counts[id]}<i class="n">{counts[id]}</i>{/if}
    </button>
  {/each}
  {#if dock.hidden.length}<button class="more" title="Hidden panels" onclick={more}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h.01M12 12h.01M19 12h.01" /></svg><span>More</span></button>{/if}
</nav>
{#if dock.open}
  <aside class="drawer" bind:this={side}>
    <div class="resize" title="Drag to resize" onpointerdown={widen}></div>
    {#each shown as id, n (id)}
      {@const Panel = VIEW[id]}
      {#if n}<div class="divide" title="Drag to resize" onpointerdown={divide}></div>{/if}
      <div class="stack" style:flex-grow={shown.length > 1 ? (n ? 1 - dock.split : dock.split) : 1}>
        <header class="dhead">
          <b>{PANELS[id]}</b>{#if counts[id]}<span class="n">{counts[id]}</span>{/if}
          <span class="grow"></span>
          <button class="tx" title="Close" aria-label="Close" onclick={() => (n ? movePanel(id, "top") : setDock({ open: false }))}>×</button>
        </header>
        <div class="pane" class:chat={id === "assistant"} id={n ? "pane2" : "pane"}>
          {#if Panel}<Panel />{/if}
        </div>
      </div>
    {/each}
  </aside>
{/if}
