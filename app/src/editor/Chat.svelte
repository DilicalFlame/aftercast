<script>
  // Claude: the owner's own Claude Code, working through aftercast's commands.
  import Icon from "../ui/Icon.svelte";
  import Choose from "../ui/Choose.svelte";
  import Prompts from "./Prompts.svelte";
  import { md, plain, unmarked } from "./md.js";
  import { app, ui, clock, ax, pickOn, sendAsk, change, keepPrompt, api, fail, toast, stopClaude, askBusy, theModel, groqModels, canAsk, seekTo, reveal, shown, play, lineAt, secs } from "./core.svelte.js";

  let { about, how = shown } = $props(); // in Shorts and Motion: what is open there, for Claude to know, and its own clock
  let view = $state("talk"); // in place of the talk: the kept prompts, or the earlier chats
  let chats = $state.raw([]);
  const chatsDo = async body => { try { chats = await api("api/chats", body); app.A = await api("api/assistant"); return true; } catch (e) { fail(e); } };
  const showChats = async () => { if (view === "chats") { view = "talk"; return; } try { chats = await api("api/chats"); view = "chats"; } catch (e) { fail(e); } };
  const toChat = body => chatsDo(body).then(ok => { if (ok) view = "talk"; });
  // Pictures pasted, dropped or picked, sent along with what is written.
  const PICTURE = /^image\/(png|jpeg|gif|webp)$/;
  let picker = $state();
  function attach(files, e) {
    const list = [...files].filter(f => PICTURE.test(f.type));
    if (!list.length) return;
    e?.preventDefault(); e?.stopPropagation();
    for (const f of list) { const r = new FileReader(); r.onload = () => { if (ui.pasted.length < 8) ui.pasted = [...ui.pasted, r.result]; }; r.readAsDataURL(f); }
  }
  const long = t => t.length > 420 || t.split("\n").length > 9; // folded until it is asked for
  let whole = $state([]);
  const ask = text => { view = "talk"; sendAsk(text, about?.(), how); };
  let A = $derived(app.A), P = $derived(app.P);
  const edits = n => n + (n > 1 ? " edits" : " edit");
  let scoped = $derived(pickOn() && !ui.noScope); // what the question is about: the selection when there is one
  const models = () => [...(A?.claude ? [["sonnet", "Sonnet"], ["opus", "Opus"], ["haiku", "Haiku"]] : []), ...groqModels().map(m => ["groq:" + m, m.split("/").pop()])];
  const showIt = ids => { const o = P.ops.find(o => ids.includes(o.id)); if (o) { seekTo(Math.max(0, o.ranges[0][0] - 1.5)); reveal(lineAt(o.ranges[0][0]) || 1, true); play(); } };
  const done = o => (o.ranges.length > 1 ? o.ranges.length + " places" : clock(ax(o.ranges[0][0]), 0)) + ": " + o.why + ", " + secs(o.seconds);
  const copy = text => navigator.clipboard.writeText(text).then(() => toast("Copied.", false, 1500), fail);
  function press(e) { // a time or a Copy in what is written
    const at = e.target.closest(".at"), code = e.target.closest(".copy");
    if (at) how.go(at.dataset.src ? +at.dataset.src : how.source(+at.dataset.at)); else if (code) copy(code.closest(".code").querySelector("pre").textContent);
  }
  let log, end = true; // the talk stays at its end while it grows
  $effect.pre(() => { A; ui.steps; if (log) end = log.scrollHeight - log.scrollTop - log.clientHeight < 60; });
  $effect(() => { A; ui.steps; if (end) log.scrollTop = log.scrollHeight; });
</script>

<div class="phead"><h2>Claude</h2>
  <button class="tool" aria-label="Earlier chats" title="Earlier chats" aria-pressed={view === "chats"} disabled={!!app.claude?.running} onclick={showChats}><Icon name="list" size={18} /></button>
  <button class="tool" aria-label="New chat" title="A new chat. This one is kept among the earlier ones" disabled={!A?.turns.length || !!app.claude?.running} onclick={() => toChat({ new: true })}><Icon name="plus" size={18} /></button></div>
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div id="chatlog" class="pbox" bind:this={log} onclick={press}>
  {#if view === "prompts"}
    <Prompts {about} onchat={() => (view = "talk")} />
  {:else if view === "chats"}
    {#each chats as c (c.id)}
      <div class="prow chat"><button class="grow" title={c.title} onclick={() => toChat({ open: c.id })}>{c.title}</button><small>{c.turns}</small>
        <button class="tool" aria-label="Delete this chat" title="Delete" onclick={() => chatsDo({ remove: c.id })}><Icon name="trash" size={16} /></button></div>
    {:else}<p class="none">No earlier chats.</p>{/each}
  {:else if !canAsk()}
    <p class="none">Claude works here through Claude Code, and it is not on this computer. A Groq key in Settings does for the small things.</p>
  {:else if !A.turns.length || ui.fresh}
    <div class="firsts">{#each app.Prompts as p (p.id)}<button title={p.text} onclick={() => ask(p.text)}>{p.title}</button>{/each}</div>
  {:else}
    {#each A.turns as t, i}
      {@const live = A.running && i === A.turns.length - 1}
      {@const all = ui.steps === i}
      {@const mine = P.ops.filter(o => t.ops.includes(o.id))}
      <div class="turn">
        <div class="ask">{#if t.pictures?.length}<div class="pics">{#each t.pictures as p}<img src="media/chat/{p}" alt="What was sent" onload={() => { if (end) log.scrollTop = log.scrollHeight; }}>{/each}</div>{/if}
          {#if t.prompt}<p class:folded={long(t.prompt) && !whole.includes(i)}>{@html plain(t.prompt, how)}</p>{/if}
          {#if long(t.prompt)}<button class="more" onclick={() => (whole = whole.includes(i) ? whole.filter(x => x !== i) : [...whole, i])}>{whole.includes(i) ? "Show less" : "Show all"}</button>{/if}{#if t.range}<small>{clock(ax(t.range[0]), 0)} to {clock(ax(t.range[1]), 0)}</small>{/if}</div>
        <div class="tools mine"><button class="tool" aria-label="Copy the prompt" title="Copy the prompt" onclick={() => copy(t.prompt)}><Icon name="copy" size={15} /></button>
          <button class="tool" aria-label="Keep this prompt" title="Keep this prompt" onclick={() => keepPrompt(t.prompt)}><Icon name="flag" size={15} /></button></div>
        {#each all ? t.steps : live ? t.steps.slice(-4) : [] as x}
          {#if x.kind === "run"}<div class="st mono" title={x.text}>{x.text.replace(/ --session \S+/g, "")}</div>
          {:else}<div class="md">{@html md(x.text, how)}</div>{/if}
        {/each}
        {#if live}<div class="st">Working on it</div>{/if}
        {#if t.reply && !t.error}<div class="md">{@html md(t.reply, how)}</div>
          <div class="tools"><button class="tool" aria-label="Copy the reply" title="Copy the reply" onclick={() => copy(unmarked(t.reply, how))}><Icon name="copy" size={15} /></button></div>{/if}
        {#if t.error}<div class="bad">{t.error.split("\n")[0]}</div>{:else if t.stopped}<div class="st">Stopped.</div>{/if}
        {#if t.ops.length}
          {#each mine.slice(0, 5) as o (o.id)}<div class="did"><Icon name="check" size={16} />{done(o)}</div>{/each}
          {#if mine.length > 5}<div class="did"><Icon name="check" size={16} />and {mine.length - 5} more</div>{/if}
          {#if mine.length}<div class="acts"><button class="btn small raised" onclick={() => showIt(t.ops)}><Icon name="play" size={18} />Show me</button><button class="quiet" onclick={() => change("api/undo", { ids: t.ops })}><Icon name="undo" size={16} />Undo all of it</button></div>
          {:else}<div class="st">{edits(t.ops.length)}, undone</div>{/if}
        {/if}
        {#if t.steps.length && !live}<button class="st" aria-pressed={all} onclick={() => (ui.steps = all ? -1 : i)}>{all ? "Hide what it did" : `What it did, ${t.steps.length} ${t.steps.length > 1 ? "steps" : "step"}`}</button>{/if}
      </div>
    {/each}
  {/if}
</div>
<div class="composer" role="group" aria-label="Ask Claude" ondragover={e => { if (e.dataTransfer.types.includes("Files")) { e.preventDefault(); e.stopPropagation(); } }} ondrop={e => attach(e.dataTransfer.files, e)}>
  {#if about?.()?.motion}<div class="scope">About {about().motion}</div>
  {:else if about?.()}<div class="scope">About {about().id} at {about().at} s{about().layer ? ", layer " + about().layer : ""}</div>
  {:else if pickOn()}
    <button class="scope" onclick={() => (ui.noScope = !ui.noScope)}>{scoped ? `About ${clock(ax(ui.pick[0]))} to ${clock(ax(ui.pick[1]))}` : "About all of it"}{#if scoped}<Icon name="close" size={14} />{/if}</button>
  {/if}
  {#if ui.pasted.length}<div class="pics">{#each ui.pasted as p, i}<span><img src={p} alt="Goes with it"><button aria-label="Leave it out" title="Leave it out" onclick={() => (ui.pasted = ui.pasted.filter((_, j) => j !== i))}><Icon name="close" size={13} /></button></span>{/each}</div>{/if}
  <textarea id="askbox" class="say" rows="2" onpaste={e => attach(e.clipboardData.files, e)} placeholder="Ask for a change" aria-label="Ask for a change" disabled={!canAsk()} bind:value={ui.draft}
    onkeydown={e => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); ask(); } }}></textarea>
  <div class="foot">
    <button class="tool" aria-label="Kept prompts" title="Kept prompts" aria-pressed={view === "prompts"} onclick={() => (view = view === "prompts" ? "talk" : "prompts")}><Icon name="flag" size={18} /></button>
    <button class="tool" aria-label="Add a picture" title="Add a picture, or paste one" onclick={() => picker.click()}><Icon name="pic" size={18} /></button>
    <input type="file" class="sr" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-hidden="true" bind:this={picker} onchange={() => { attach(picker.files); picker.value = ""; }}>
    {#if ui.draft.trim()}<button class="tool" aria-label="Keep as a prompt" title="Keep what is written as a prompt" onclick={() => keepPrompt(ui.draft)}><Icon name="plus" size={18} /></button>{/if}
    {#if models().length}<Choose value={theModel()} options={models()} pick={v => (ui.model = v)} label="Who answers" />{/if}
    <span class="grow"></span>
    {#if A?.running}<button id="send" aria-label="Stop" title="Stop" onclick={stopClaude}><Icon name="close" size={20} /></button>
    {:else}<button id="send" aria-label="Send" title="Send (Enter)" disabled={!canAsk() || askBusy()} onclick={() => ask()}><Icon name="send" size={20} /></button>{/if}</div>
</div>

<style>
  .phead { flex: none; } .pbox { padding: 8px 12px 20px 18px; mask-image: linear-gradient(#000 calc(100% - 20px), #0000); }
  .chat button.grow { text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } small { color: var(--dim); font-size: 13.5px; }
  .firsts { display: grid; gap: 6px; } .firsts button { text-align: left; padding: 12px 14px; border-radius: 14px; background: var(--raised); font-weight: 500; } .firsts button:hover { background: var(--hover); }
  .turn { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; margin-bottom: 22px; justify-items: start; line-height: 1.45; } .turn > :global(.md) { width: 100%; overflow-wrap: anywhere; }
  .ask { justify-self: end; position: relative; max-width: 88%; padding: 10px 14px; border-radius: 18px; background: var(--raised); } .ask p { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; } .folded { max-height: 11.6em; overflow: hidden; mask-image: linear-gradient(#000 60%, #0000); } .more { color: var(--dim); font-size: 14px; font-weight: 600; min-height: 0; padding: 4px 0 0; } .more:hover { color: var(--text); }
  .pics { flex: none; display: flex; flex-wrap: wrap; gap: 6px; } .ask .pics { margin-bottom: 6px; } .ask .pics img { max-width: 100%; max-height: 180px; border-radius: 10px; } .composer .pics { padding: 2px 6px 6px 0; } .composer .pics span { position: relative; } .composer .pics img { height: 56px; max-width: 110px; object-fit: cover; border-radius: 10px; display: block; } .composer .pics button { position: absolute; right: -6px; top: -6px; width: 20px; height: 20px; min-height: 0; border-radius: 50%; display: grid; place-items: center; background: var(--hover); }
  .ask p, .turn :global(.md), .bad, .st { user-select: text; } .turn :global(.md button) { user-select: none; }
  .tools { display: flex; margin: -4px 0 0 -6px; opacity: .55; } .tools:hover, .tools:focus-within, .turn:hover .tools { opacity: 1; } .mine { justify-self: end; margin: -6px -2px 0 0; } .tools .tool { width: 30px; height: 28px; min-height: 0; border-radius: 9px; }
  .turn :global(.at) { display: inline; min-height: 0; padding: 0 2px; border-radius: 5px; color: var(--sky-text); font: inherit; font-weight: 600; font-variant-numeric: tabular-nums; user-select: text; text-decoration: underline; text-decoration-color: color-mix(in srgb, currentColor 40%, transparent); text-underline-offset: 3px; } .turn :global(.at:hover) { text-decoration-color: currentColor; background: var(--raised); }
  .turn :global(.code) { border-radius: 12px; overflow: hidden; background: var(--page); } .turn :global(.top) { display: flex; justify-content: space-between; align-items: center; padding: 3px 4px 3px 12px; background: var(--raised); color: var(--dim); font: 500 13px var(--mono); } .turn :global(.copy) { height: 26px; min-height: 0; padding: 0 9px; border-radius: 8px; font: 600 13px var(--font, inherit); color: var(--dim); } .turn :global(.copy:hover) { color: var(--text); background: var(--hover); } .turn :global(.code pre) { margin: 0; border: 0; border-radius: 0; padding: 10px 12px; user-select: text; }
  .st { color: var(--faint); font-size: 14px; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } button.st:hover { color: var(--text); } .st.mono { font-size: 12px; }
  .did { display: flex; gap: 10px; color: var(--dim); } .did :global(svg) { color: var(--moss-text); margin-top: 2px; flex: none; }
  .acts { display: flex; align-items: center; gap: 4px; margin-top: 4px; }
  .composer { flex: 0 1 auto; min-height: 118px; max-height: 68%; margin: 4px 12px 12px; padding: 12px 8px 8px 14px; border-radius: 18px; background: var(--page); display: flex; flex-direction: column; gap: 4px; } .composer:focus-within { box-shadow: 0 0 0 2px var(--marigold); }
  .scope { flex: none; color: var(--sky-text); font-size: 14px; display: flex; align-items: center; gap: 6px; }
  textarea { flex: 0 1 auto; min-height: 2.9em; field-sizing: content; overflow-y: auto; border: 0; background: none !important; resize: none; outline: none; width: 100%; padding: 0; line-height: 1.45; }
  .foot { flex: none; display: flex; align-items: center; gap: 2px; margin-left: -8px; }
  #send { width: 38px; height: 38px; border-radius: 12px; background: var(--marigold); color: var(--on-marigold); display: grid; place-items: center; } #send:disabled { opacity: .45; }
</style>
