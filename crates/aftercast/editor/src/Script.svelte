<script>
  // The transcript: every line with its words, cut lines folded into runs.
  import { untrack } from "svelte";
  import { tick } from "svelte";
  import { app, ui, nr, unfolded, scriptRows, KIND, clock, secs, toEdit, inside, cutLines, setPick, seekTo, play, resetMarks, change, panelShown, q, loadVideos } from "./core.svelte.js";
  import { pausePop, spellPop } from "./menus.js";
  // The lines a video is cut from: their words are its captions, so those are the ones worth fixing.
  $effect(() => { if (app.P?.ready && !app.V) untrack(loadVideos); });
  let inVideos = $derived((app.V?.items ?? []).flatMap(x => x.cuts));
  const used = c => !c.noise && inVideos.some(k => c.e > k.start && c.s < k.end);
  import Gap from "./Gap.svelte";

  let P = $derived(app.P);
  let rows = $derived(scriptRows(P));
  let squiggles = $derived(panelShown("spelling")); // they come and go with the Spelling panel
  $effect(() => { rows; squiggles; untrack(resetMarks); });

  function click(e) {
    const act = e.target.closest("[data-act]"), line = e.target.closest(".line"), run = e.target.closest(".run"), gap = e.target.closest("[data-gap]");
    if (gap) return pausePop(gap);
    if (act && run) return cutLines(+run.dataset.first, +run.dataset.last, true);
    if (act && line) return cutLines(+line.dataset.n, +line.dataset.n, act.dataset.act === "restore");
    if (run) { const n = +run.dataset.first; return unfolded.has(n) ? unfolded.delete(n) : unfolded.add(n); }
    if (!line || e.target.closest("#rewrite")) return;
    if (String(getSelection())) return; // dragging over words selects them
    ui.sel = +line.dataset.n; setPick(null);
    const w = e.target.closest("[data-s]"); if (w) seekTo(+w.dataset.s);
    if (w?.dataset.sp) spellPop(w, P.spells.find(f => f.id === +w.dataset.sp));
  }
  // A line written again by hand: Enter keeps it, Esc leaves it as it was.
  $effect(() => { if (ui.rewrite) tick().then(() => { const box = q("#rewrite"); if (box && document.activeElement !== box) { box.focus(); box.select(); } }); });
  async function keep(c, box) {
    if (ui.rewrite !== c.n) return;
    const text = box.value.replace(/\s+/g, " ").trim();
    ui.rewrite = 0;
    if (text && text !== c.t) await change("/api/line", { n: c.n, text });
    q("#script")?.focus();
  }
  function typing(e, c) {
    if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); keep(c, e.target); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); ui.rewrite = 0; q("#script")?.focus(); }
  }
  function twice(e) { if (e.target.closest(".line") && !e.target.closest("#rewrite")) { getSelection().removeAllRanges(); setPick(null); play(); } }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
<div id="script" tabindex="0" aria-label="Transcript" onclick={click} ondblclick={twice} onscroll={() => (nr.scrolled = performance.now())}>
  {#each rows as r}
    {#if r.run}
      <div class="run" data-first={r.first} data-last={r.last} aria-expanded={r.open}>
        <span>{r.open ? "▾" : "▸"}</span><span class="grow">{r.run.length} {r.run.length > 1 ? "lines" : "line"} cut · {secs(r.len)}{r.why ? " · " + r.why : ""}</span>
        <button class="btn small" data-act="restore-run">Restore</button></div>
    {:else}
      {@const c = r.c}
      {@const after = P.gapOf.get(c.e.toFixed(2))}
      <div class="line" class:cut={c.cut} class:sel={ui.sel === c.n} data-n={c.n}>
        <span class="t" data-s={c.s}>{clock(c.cut ? c.s : toEdit(c.s))}{#if used(c)}<i class="inv" title="In a video: its captions are these words"></i>{/if}</span>
        {#if ui.rewrite === c.n}
          <textarea id="rewrite" class="text" rows="1" aria-label="The line, to write again" value={c.t} onkeydown={e => typing(e, c)} onblur={e => keep(c, e.target)}></textarea>
        {:else}
        <span class="text">
          {#each c.w as w, i}
            {@const f = squiggles && P.spellOf.get(c.n + ":" + i)}
            <span class={["w", !c.cut && inside((w[1] + w[2]) / 2, P.removed) && "out", w[3] < 0.5 && "unsure", f && "sp", f && (f.to ? "fixed" : f.kind), f && f.id === ui.spell && "at"]} data-sp={f ? f.id : null} title={f ? (f.to ? "was " + f.word : f.fixes[0]) : null} data-s={w[1]} data-e={w[2]}>{w[0]}</span>{" "}
          {:else}
            <span class="w" data-s={c.s} data-e={c.e}>{c.t}</span>
          {/each}
        </span>
        {/if}
        <span class="side">
          {#each P.tags.get(c.n) || [] as k}<span class="tag {k}">{KIND[k][2]}</span>{/each}
          <button class="btn small do" title="Write this line again (F2)" onclick={e => { e.stopPropagation(); ui.sel = c.n; ui.rewrite = c.n; }}>Rewrite</button>
          <button class="btn small do" data-act={c.cut ? "restore" : "cut"}>{c.cut ? "Restore" : "Cut"}</button>
          {#if !c.cut}<span class="after">{#if after && (after.quiet >= 0.5 || after.own)}<Gap x={after} />{/if}</span>{/if}
        </span>
      </div>
    {/if}
  {/each}
</div>
