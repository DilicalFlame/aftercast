<script>
  // The transcript: every line with its words, cut lines folded into runs.
  import { tick, untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "./pop.js";
  import { app, ui, nr, audio, FONTS, letters, setLetters, select, reveal, askAbout, pickDo, unfolded, scriptRows, KIND, clock, secs, toEdit, inside, cutLines, setPick, seekTo, play, resetMarks, change, panelShown, q, loadVideos } from "./core.svelte.js";
  import { pausePop, spellPop, hearItems } from "./menus.js";
  let { head = true } = $props(); // Shorts shows the lines without their heading
  // The lines a video is cut from: their words are its captions, so those are the ones worth fixing.
  $effect(() => { if (app.P?.ready && !app.V) untrack(loadVideos); });
  let inVideos = $derived((app.V?.items ?? []).flatMap(x => x.cuts));
  import Gap from "./Gap.svelte";
  import People from "./words/People.svelte";
  import Languages from "./words/Languages.svelte";
  import Other from "./words/Other.svelte";
  import { beside, langs, loadLanguages } from "./languages.svelte.js";
  import { byLine, caps, SPEED } from "./captions.svelte.js";

  let P = $derived(app.P);
  let rows = $derived(scriptRows(P)), quick = $derived(byLine(P.chunks, caps.all)); // lines with a caption that is hard to read in its time
  let squiggles = $derived(panelShown("spelling")); // they come and go with the Spelling panel
  $effect(() => { rows; squiggles; untrack(resetMarks); });

  /* ---- who says a line, and what it is in the language beside ---- */
  let side = $state(""), lang = $derived(beside()); // the strip that is open: people or languages
  $effect(() => { P.chunks; untrack(loadLanguages); });
  let named = $derived(new Map((P.people ?? []).map(p => [p.n, p.name || "Person " + p.n]))), several = $derived(named.size > 1);
  let turns = $derived.by(() => { let was = 0; const out = new Set(); for (const { c } of rows) if (several && c && !c.cut && !c.sound && c.who) { if (c.who !== was) out.add(c.n); was = c.who; } return out; }); // the lines at which somebody else begins
  const whose = (e, c) => { e.stopPropagation(); const to = n => change("api/who/lines", { lines: [c.n], n }); menu(e, [...P.people.map(p => [named.get(p.n), () => to(p.n), null, p.n === c.who]), "-", ["Somebody new", () => to(P.people.length + 1)]], { under: e.currentTarget }); };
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
    if (text && text !== c.t) await change("api/line", { n: c.n, text });
    q("#script")?.focus();
  }
  function typing(e, c) {
    if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); keep(c, e.target); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); ui.rewrite = 0; q("#script")?.focus(); }
  }
  /* ---- looking for words ---- */
  let looking = $state(false), sought = $state(""), box = $state();
  let hits = $derived(sought.trim() ? P.chunks.filter(c => (c.t + " " + (named.get(c.who) ?? "")).toLowerCase().includes(sought.trim().toLowerCase())).map(c => c.n) : []);
  function next(d) {
    if (!hits.length) return;
    const i = hits.indexOf(ui.sel), n = hits[i < 0 ? 0 : (i + d + hits.length) % hits.length];
    select(n, true); reveal(n);
  }
  // To the line at the playhead, or the last one before it that has a row.
  function here() {
    const t = audio.currentTime, r = rows.findLast(r => (r.c ?? r.run[0]).s <= t) ?? rows[0];
    if (r) reveal(r.c?.n ?? P.chunks.findLast(c => c.cut && !c.noise && c.s <= t && c.n <= r.last).n, true);
  }
  function look() { looking = !looking; sought = ""; if (looking) tick().then(() => box?.focus()); }
  const letterMenu = e => menu(e, [...FONTS.map(([name]) => [name, () => setLetters({ font: name }), null, letters.font === name]), "-",
    ["Larger", () => setLetters({ size: Math.min(28, letters.size + 1) })], ["Smaller", () => setLetters({ size: Math.max(13, letters.size - 1) })]], { under: e.currentTarget });
  let alone = $derived(!P.picture && !app.Q?.seq.clips.length); // sound alone: there is room for more beside the line
  function twice(e) { if (e.target.closest(".line") && !e.target.closest("#rewrite")) { getSelection().removeAllRanges(); setPick(null); play(); } }
</script>

{#if head}
  <div class="phead"><h2>Words</h2>
    <button class="tool" title="Go to the current time" aria-label="Go to the current time" onclick={here}><Icon name="clock" size={18} /></button>
    <button class="tool" aria-pressed={looking} title="Find words" aria-label="Find words" onclick={look}><Icon name="search" size={18} /></button>
    <button class="tool" aria-pressed={side === "people"} title="Who speaks" aria-label="Who speaks" onclick={() => (side = side === "people" ? "" : "people")}><Icon name="user" size={18} /></button>
    <button class="tool" aria-pressed={side === "languages"} title="Other languages" aria-label="Other languages" onclick={() => (side = side === "languages" ? "" : "languages")}><Icon name="globe" size={18} /></button>
    <button class="tool" title="Letters" aria-label="Letters" onclick={letterMenu}><Icon name="text" size={18} /></button>
  </div>
  {#if looking}
    <div class="find"><input type="search" bind:this={box} bind:value={sought} placeholder="Find words" aria-label="Find words"
      onkeydown={e => { if (e.key === "Enter") { e.preventDefault(); next(e.shiftKey ? -1 : 1); } else if (e.key === "Escape") look(); }}>
      {#if sought.trim()}<small>{hits.length}</small>{/if}</div>
  {/if}
  {#if side === "people"}<People />{:else if side === "languages" && langs.all.length}<Languages />{/if}
{/if}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
<div id="script" class="pbox say" tabindex="0" aria-label="Your words" onclick={click} ondblclick={twice} onscroll={() => (nr.scrolled = performance.now())}>
  {#each rows as r}
    {#if r.run}
      <div class="run" data-first={r.first} data-last={r.last} aria-expanded={r.open}>
        <Icon name="cut" size={15} /><span class="grow">{r.run.length} {r.run.length > 1 ? "lines" : "line"} cut, {secs(r.len)}{r.why ? ", " + r.why : ""}</span>
        <button class="quiet" data-act="restore-run">Put back</button></div>
    {:else}
      {@const c = r.c}
      {@const after = P.gapOf.get(c.e.toFixed(2))}
      {@const held = ui.sel === c.n}
      <div class="line" class:cut={c.cut} class:sound={c.sound} class:sel={held} class:hit={hits.includes(c.n)} data-n={c.n}>
        <time class="t" data-s={c.s}>{clock(c.cut ? c.s : toEdit(c.s), 0)}</time>
        <div class="mid">
        {#if turns.has(c.n)}<button class="who say" style:--who="var(--who-{((c.who - 1) % 6) + 1})" title="Somebody else says it?" onclick={e => whose(e, c)}><i></i>{named.get(c.who)}</button>{/if}
        {#if ui.rewrite === c.n}
          <textarea id="rewrite" class="text" rows="1" aria-label="The line, to write again" value={c.t} onkeydown={e => typing(e, c)} onblur={e => keep(c, e.target)}></textarea>
        {:else}
        <p class="text">
          {#each c.w as w, i}
            {@const f = squiggles && P.spellOf.get(c.n + ":" + i)}
            <span class={["w", !c.cut && inside((w[1] + w[2]) / 2, P.removed) && "out", w[3] < 0.5 && "unsure", f && "sp", f && (f.to ? "fixed" : f.kind), f && f.id === ui.spell && "at"]} data-sp={f ? f.id : null} title={f ? (f.to ? "was " + f.word : f.fixes[0]) : null} data-s={w[1]} data-e={w[2]}>{w[0]}</span>{" "}
          {:else}
            <span class="w" data-s={c.s} data-e={c.e}>{c.t}</span>
          {/each}
        </p>
        {/if}
        {#if lang && !c.cut}<Other {lang} n={c.n} />{/if}
        {#if held && ui.rewrite !== c.n}
          <div class="do">
            {#if c.cut}<button class="quiet" data-act="restore">Put back</button>
            {:else}
              <button class="quiet" title="F2" onclick={e => { e.stopPropagation(); ui.rewrite = c.n; }}>Write again</button>
              {#if c.sound}<button class="quiet" title="It is no line any more" onclick={e => { e.stopPropagation(); change("api/line", { n: c.n, text: "" }); }}>Take out</button>{:else}
              {#if several && !turns.has(c.n)}<button class="quiet" title="Who says it" onclick={e => whose(e, c)}><Icon name="user" size={16} />{named.get(c.who) ?? "Nobody"}</button>{/if}
              <button class="quiet" title="X" data-act="cut"><Icon name="cut" size={16} />Cut</button>
              {#if alone}<button class="quiet" title="No sound, the same time" onclick={e => { e.stopPropagation(); setPick(c.s, c.e); pickDo("mute"); }}><Icon name="mute" size={16} />Silence</button>{/if}
              <button class="quiet" title="Written anew from its sound" onclick={e => { e.stopPropagation(); menu(e, hearItems([c.s, c.e]), { under: e.currentTarget }); }}><Icon name="vol" size={16} />Hear again</button>
              {#if alone && app.A?.claude}<button class="quiet" onclick={e => { e.stopPropagation(); askAbout(c.s, c.e); }}><Icon name="spark" size={16} />Ask Claude</button>{/if}{/if}
            {/if}
          </div>
        {/if}
        </div>
        {#if !c.cut && quick.has(c.n)}{@const k = quick.get(c.n)}<i class="pace l{k.level}" title="{SPEED[k.level]}: {k.pace} letters a second"></i>{/if}
        <span class="side">
          {#each P.tags.get(c.n) || [] as k}<i class="tag" title={KIND[k][2]}></i>{/each}
          {#if !c.cut && after && (after.quiet >= 0.5 || after.own)}<Gap x={after} />{/if}
        </span>
      </div>
    {/if}
  {/each}
</div>

<style>
  #script { outline: none; position: relative; }
  .find { position: relative; padding: 4px 14px 4px; } .find small { position: absolute; right: 28px; top: 15px; color: var(--dim); }
  .line { display: grid; grid-template-columns: 40px minmax(0, 1fr) auto; gap: 16px; padding: 5px 10px 5px 8px; border-radius: 14px; }
  .line { position: relative; } .pace { position: absolute; left: 0; top: 7px; bottom: 7px; width: 4px; border-radius: 2px; background: var(--marigold); } .pace.l2 { background: var(--red); }
  .line:hover { background: color-mix(in srgb, var(--raised) 45%, transparent); }
  .sel { background: var(--raised) !important; padding-top: 6px; } .sel .text { font-weight: 600; }
  .t { cursor: pointer; line-height: calc(var(--script-size) * var(--script-gap)); padding-top: 1px; }
  .line:global([data-now]) .t { color: var(--marigold-text); }
  .text { font-size: var(--script-size); line-height: var(--script-gap); margin: 0; }
  textarea.text { width: 100%; resize: none; border: 0; border-radius: 8px; background: var(--page); outline: 2px solid var(--marigold); padding: 2px 8px; margin: 0 -8px; field-sizing: content; font-weight: 500 !important; }
  .do { display: flex; margin: 4px 0 2px -10px; flex-wrap: wrap; }
  .who { display: flex; align-items: center; gap: 7px; font-size: 14px; font-weight: 600; color: var(--who); margin: 4px 0 1px; max-width: 100%; } .who i { width: 8px; height: 8px; border-radius: 50%; background: currentColor; flex: none; } .who:hover { text-decoration: underline; text-underline-offset: 3px; }
  .sound .text { color: var(--dim); font-style: italic; }
  .cut .text { color: var(--faint); text-decoration: line-through; }
  .hit .text { text-decoration: underline 2px var(--marigold); text-underline-offset: 5px; }
  .side { display: flex; align-items: center; gap: 8px; height: calc(var(--script-size) * var(--script-gap)); }
  .tag { width: 7px; height: 7px; border-radius: 50%; background: var(--marigold); }
  .w { cursor: pointer; border-radius: 4px; }
  .w:hover { background: var(--hover); }
  .w:global([data-pk]) { background: color-mix(in srgb, var(--marigold) 30%, transparent); }
  .w:global([data-on]) { background: var(--marigold); color: var(--on-marigold); box-shadow: 0 0 0 2px var(--marigold); }
  .unsure { text-decoration: underline dotted var(--faint); text-underline-offset: 4px; }
  .sp { text-decoration: underline wavy var(--red) 1.5px; text-underline-offset: 5px; } .sp.script { text-decoration-color: var(--sky); } .sp.fixed { text-decoration: underline var(--moss) 2px; }
  .sp.at { background: var(--hover); }
  .out { color: var(--faint); text-decoration: line-through; }
  .run { display: flex; align-items: center; gap: 9px; margin: 2px 0; padding: 2px 4px 2px 30px; color: var(--faint); font-size: 14px; cursor: pointer; border-radius: 12px; }
  .run:hover { color: var(--dim); }
</style>
