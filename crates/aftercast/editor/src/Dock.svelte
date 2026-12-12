<script>
  // The panels beside the lines: tabs in one row or two. A tab is dragged to another place
  // or row; the edge of the dock and the line between the rows are dragged to resize.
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
  import ClipPanel from "./ClipPanel.svelte";

  let { children } = $props();
  const VIEW = { board: Board, clip: ClipPanel, review: Review, pauses: Pauses, spelling: Spelling, history: History, assistant: Chat, chapters: Chapters, description: Description };
  let P = $derived(app.P);
  let counts = $derived({
    board: app.Q?.board?.scenes?.length || "", review: P.items.length, history: P.ops.length, spelling: P.spells.filter(f => !f.to).length,
    pauses: P.pauses.max_s == null ? "" : P.pz.filter(g => g.quiet - P.pauses.max_s >= 0.1).length,
  });
  let rows = $derived(dock.bottom.length ? ["top", "bottom"] : ["top"]);
  // Code elsewhere asks for a panel by name (ui.tab): it shows wherever it lives.
  $effect(() => { const id = ui.tab; if (id && dock.at[rowOfPanel(id)] !== id) openPanel(id); });
  const pick = id => { openPanel(id); };

  /* ---- dragging a tab ---- */
  let held = $state(""), over = $state(""); // the tab in hand; what it is over: a tab, a row, "new"
  const drop = (to, before) => e => { e.preventDefault(); e.stopPropagation(); if (held) movePanel(held, to, before); held = over = ""; };
  const hover = what => e => { if (held) { e.preventDefault(); e.stopPropagation(); over = what; } };

  /* ---- menus ---- */
  function tabMenu(e, id) {
    e.preventDefault(); e.stopPropagation();
    const row = rowOfPanel(id), list = dock[row], i = list.indexOf(id);
    menu(e, [
      [row === "top" ? "Move to a second row" : "Move to the first row", () => movePanel(id, row === "top" ? "bottom" : "top")],
      i > 0 && ["Move left", () => movePanel(id, row, list[i - 1])],
      i < list.length - 1 && ["Move right", () => movePanel(id, row, list[i + 2])],
      "-", ["Hide", () => movePanel(id, "hidden")],
    ]);
  }
  function more(e) {
    menu(e, [
      ...Object.entries(PANELS).map(([id, name]) => [name + (rowOfPanel(id) === "hidden" ? " (hidden)" : ""), () => pick(id)]),
      "-", [dock.left ? "Panels on the right" : "Panels on the left", () => setDock({ left: !dock.left })],
      ["Panels as they were at first", () => setDock({ top: Object.keys(PANELS), bottom: [], hidden: [], width: 372, split: 0.55, left: false })],
    ]);
  }

  /* ---- sizes ---- */
  let side = $state();
  function widen(e) {
    e.currentTarget.setPointerCapture(e.pointerId);
    const move = ev => { const r = side.getBoundingClientRect(); dock.width = Math.round(Math.max(280, Math.min(innerWidth * 0.7, dock.left ? ev.clientX - r.left : r.right - ev.clientX))); };
    const el = e.currentTarget, done = () => { el.removeEventListener("pointermove", move); setDock({}); };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", done, { once: true });
  }
  function divide(e) {
    e.currentTarget.setPointerCapture(e.pointerId);
    const first = side.querySelector(".stack"), top = first.getBoundingClientRect().top, all = side.getBoundingClientRect().bottom - top;
    const move = ev => { dock.split = Math.max(0.15, Math.min(0.85, (ev.clientY - top) / all)); };
    const el = e.currentTarget, done = () => { el.removeEventListener("pointermove", move); setDock({}); };
    el.addEventListener("pointermove", move); el.addEventListener("pointerup", done, { once: true });
  }
  const wheel = e => { if (e.deltaY && !e.deltaX) e.currentTarget.scrollLeft += e.deltaY; };
  const intoView = (el, on) => { if (on) el.scrollIntoView({ block: "nearest", inline: "nearest" }); return { update(on) { if (on) el.scrollIntoView({ block: "nearest", inline: "nearest" }); } }; };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<aside bind:this={side} ondragend={() => (held = over = "")}>
  <div class="resize" title="Drag to resize" onpointerdown={widen}></div>
  {@render children?.()}
  {#each rows as row, n (row)}
    {#if n}<div class="divide" title="Drag to resize" onpointerdown={divide}></div>{/if}
    {@const at = dock.at[row]}
    {@const Panel = VIEW[at]}
    <div class="stack" class:over={over === row} data-row={row} style:flex-grow={rows.length > 1 ? (n ? 1 - dock.split : dock.split) : 1} ondragover={hover(row)} ondrop={drop(row)}>
      <div class="tabs" role="tablist" aria-label="Panels" onwheel={wheel}>
        {#each dock[row] as id (id)}
          <button role="tab" draggable="true" data-tab={id} aria-selected={at === id} class:before={over === id} use:intoView={at === id}
            onclick={() => pick(id)} oncontextmenu={e => tabMenu(e, id)}
            ondragstart={e => { held = id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", id); }}
            ondragover={hover(id)} ondrop={drop(row, id)}>{PANELS[id]}<span class="n">{counts[id] || ""}</span></button>
        {/each}
        <button class="more tx" aria-label="All panels" title="All panels, and where they sit" onclick={more}>⋯</button>
      </div>
      <div class="pane" class:chat={at === "assistant"} id={n ? "pane2" : "pane"}>
        {#if Panel}<Panel />{/if}
      </div>
    </div>
  {/each}
  {#if held && rows.length === 1}<div class="dropzone" class:over={over === "new"} ondragover={hover("new")} ondrop={drop("bottom")}>Drop here for a second row</div>{/if}
</aside>
