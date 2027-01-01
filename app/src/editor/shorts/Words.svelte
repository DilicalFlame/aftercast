<script>
  // What is said in a short: click a word to hear from it, select some to cut them out, type to
  // correct them.
  import { app, change, loadVideos, typingIn, letGo } from "../core.svelte.js";
  import Icon from "../../ui/Icon.svelte";
  import Join from "../Join.svelte";
  let { short, play } = $props();
  let sel = $derived(short.sel), P = $derived(app.P);
  // The words these videos show as captions are written over in place, with no box to open:
  // click and type. They are kept when the words are left (or at Enter); Escape puts them
  // back. Words that stay keep their times; one written in takes its share of the time around it.
  let rev = $state(0), dirty = false; // the words are drawn afresh after each keeping
  const tidy = t => t.replace(/\s+/g, " ").trim();
  async function keepWords() {
    if (!dirty) return;
    dirty = false;
    const now = lines.map(c => [c, tidy(linesEl.querySelector(`.ln[data-n="${c.n}"]`)?.textContent ?? "")]); // a line deleted whole may take its element with it
    const changed = now.filter(([c, t]) => t !== tidy(c.t)); // a line left with no words is no longer a line: nothing was said there
    for (const [c, text] of changed) await change("api/line", { n: c.n, text });
    if (changed.length) await loadVideos(); // a video exported with the old words is now changed
    rev++;
  }
  const lineOf = node => (node?.nodeType === 1 ? node : node?.parentElement)?.closest(".ln");
  function guard(e) { // typing and deleting fix the words of a line; Cut takes them out of the video
    const s = getSelection(), kind = e.inputType ?? "";
    if (kind === "insertParagraph" || kind === "insertLineBreak") { e.preventDefault(); linesEl.blur(); return; }
    if (!lineOf(s.anchorNode) || lineOf(s.anchorNode) !== lineOf(s.focusNode)) { e.preventDefault(); return; }
    dirty = true;
  }
  let fixing = false; // the caret was moved by the keys: the words are being fixed, and Space is a space
  function wordsKey(e) {
    if (e.key === "Escape") { dirty = fixing = false; rev++; getSelection()?.removeAllRanges(); }
    else if (/^(Arrow|Home|End)/.test(e.key)) fixing = true;
    // A click on a word is to hear from it: Space plays, until something is typed or the caret is moved by the keys.
    else if (e.key === " " && !dirty && !fixing && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); play.toggle(); }
  }
  // The lines of the stretches, and those in a gap of up to a minute between two of them, so
  // that what was cut out is still there to put back.
  // ponytail: a fixed minute; a wider gap is put back by dragging a stretch's edge.
  let spans = $derived(sel ? [...sel.cuts].sort((a, b) => a.start - b.start).reduce((out, k) => { const l = out.at(-1); if (l && k.start - l[1] <= 60) l[1] = Math.max(l[1], k.end); else out.push([k.start, k.end]); return out; }, []) : []);
  let lines = $derived(P.chunks.filter(c => !c.noise && spans.some(k => c.e > k[0] && c.s < k[1])));

  /* ---- words chosen ---- */
  let linesEl = $state(), pick = $state(null), pickAt = $state([0, 0]); // from when to when in the recording; where on the page
  let pickHas = $state([true, false]); // some of them are in the video, some are cut out
  const inVideo = (s, e) => sel.item.ranges.some(k => (s + e) / 2 >= k.start && (s + e) / 2 < k.end); // by its middle, in the stretches as they are set: the export pads them a little past their words
  function picked() {
    const s = getSelection();
    if (!s || s.isCollapsed || !linesEl?.contains(s.anchorNode)) { pick = null; return; }
    const ws = [...linesEl.querySelectorAll(".w")].filter(w => s.containsNode(w, true));
    pick = ws.length ? [+ws[0].dataset.s, +ws.at(-1).dataset.e] : null;
    pickHas = [ws.some(w => !w.classList.contains("out")), ws.some(w => w.classList.contains("out"))];
    if (pick) { const r = s.getRangeAt(0).getClientRects()[0] ?? s.getRangeAt(0).getBoundingClientRect(); pickAt = [r.left, r.top]; }
  }
  const cut = how => { if (short[how](pick)) { pick = null; getSelection()?.removeAllRanges(); } };
  function key(e) {
    if (typingIn(e) || e.ctrlKey || e.metaKey || e.altKey || !pick || !["Delete", "Backspace"].includes(e.key)) return;
    cut("cutOut"); e.preventDefault(); letGo(e);
  }
</script>

<svelte:document onkeydown={key} onselectionchange={picked} />

{#if short.joint}<Join {...short.joint} source={play.source} label="Between {short.join + 1} and {short.join + 2}" onchange={async (a, b, i) => { if (await short.trimJoin(a, b, i)) play.hearJoin(short.join); }} onplay={() => play.hearJoin(short.join)} onseek={t => play.joinSeek(t)} onloop={part => play.joinLoop(part)} onclose={() => { short.join = null; play.joinLoop(null); }} />{/if}
{#key rev}
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="lines say" bind:this={linesEl} contenteditable="plaintext-only" spellcheck="false" role="textbox" tabindex="0" aria-multiline="true" aria-label="What is said in it" title="Click a word to hear from it. Choose words to cut them. Type to correct them." onbeforeinput={guard} onkeydown={wordsKey} onpointerdown={() => (fixing = false)} ondblclick={e => { const w = e.target.closest(".w"); if (w) getSelection().selectAllChildren(w); }} onblur={() => { fixing = false; keepWords(); }}>
  {#each lines as c (c.n)}<span class="ln" data-n={c.n} class:now={play.source >= c.s && play.source < c.e}>{#each c.w?.length ? c.w : [[c.t, c.s, c.e]] as w}<span class="w" class:out={!inVideo(w[1], w[2])} data-s={w[1]} data-e={w[2]} onclick={() => { if (!getSelection().isCollapsed) return; const j = inVideo(w[1], w[2]) ? -1 : short.joinOf((w[1] + w[2]) / 2); if (j >= 0) short.join = j; else play.toLine({ s: w[1], e: w[2] }); }}>{w[0]}</span>{" "}{/each}</span>{/each}
</div>
{/key}
{#if pick}<!-- svelte-ignore a11y_no_static_element_interactions --><div class="pick" style:left="{pickAt[0]}px" style:top="{pickAt[1]}px" onmousedown={e => e.preventDefault()}>
  {#if pickHas[1]}<button onclick={() => cut("putBack")}>Put back</button>{/if}{#if pickHas[0]}<button onclick={() => cut("cutOut")}><Icon name="cut" size={16} />Cut</button><button title="The short becomes these words alone" onclick={() => cut("keepOnly")}>Keep only these</button>{/if}</div>{/if}

<style>
  .lines { outline: none; font-size: 18px; line-height: 1.65; color: var(--dim); padding: 2px 8px 10px; caret-color: var(--marigold); } .w { cursor: pointer; border-radius: 4px; } .w:hover { color: var(--text); }
  .w.out { color: var(--faint); text-decoration: line-through; } .now .w:not(.out) { color: var(--text); } .lines::selection, .lines :global(*)::selection { background: var(--marigold); color: var(--on-marigold); }
  .pick { position: fixed; z-index: 20; translate: 0 calc(-100% - 8px); display: flex; padding: 4px; border-radius: 14px; background: var(--text); color: var(--page); box-shadow: 0 8px 24px rgb(0 0 0 / .35); }
  .pick button { display: flex; align-items: center; gap: 7px; height: 34px; padding: 0 12px; border-radius: 10px; font-weight: 600; } .pick button:hover { background: color-mix(in srgb, var(--page) 15%, transparent); }
</style>
