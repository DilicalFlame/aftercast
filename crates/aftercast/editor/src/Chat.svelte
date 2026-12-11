<script>
  // Claude: the owner's own Claude Code, working through aftercast's commands.
  import Prompts from "./Prompts.svelte";
  import { app, ui, esc, clock, ax, pickOn, sendAsk, change, keepPrompt, api, fail, theModel, groqModels, canAsk } from "./core.svelte.js";

  let { about } = $props();
  let view = $state("talk"); // in place of the talk: the kept prompts, or the earlier chats
  let chats = $state.raw([]);
  const chatsDo = async body => { try { chats = await api("/api/chats", body); app.A = await api("/api/assistant"); return true; } catch (e) { fail(e); } };
  const showChats = async () => { if (view === "chats") { view = "talk"; return; } try { chats = await api("/api/chats"); view = "chats"; } catch (e) { fail(e); } };
  const toChat = body => chatsDo(body).then(ok => { if (ok) view = "talk"; });
  const I = { plus: "M8 3v10M3 8h10", chats: "M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z", prompts: "M4.5 2.5h7v11l-3.5-2.6-3.5 2.6z", keep: "M4.5 2.5h7v11l-3.5-2.6-3.5 2.6zM8 5v4M6 7h4", send: "M8 13V3M4 7l4-4 4 4" };
  let box = $state(); // it is as tall as what is written, up to half the window
  $effect(() => { ui.draft; if (!box) return; box.style.height = "auto"; box.style.height = Math.min(box.scrollHeight + 2, innerHeight * 0.5) + "px"; }); // in Videos: what is open there, for Claude to know
  const ask = text => { view = "talk"; sendAsk(text, about?.()); };
  let A = $derived(app.A), P = $derived(app.P), job = $derived(app.job);
  const rich = text => esc(text).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`([^`]+)`/g, '<span class="mono">$1</span>'); // the little markdown Claude writes
  const edits = n => n + (n > 1 ? " edits" : " edit");
  let scoped = $derived(pickOn() && !ui.noScope); // what the question is about: the selection when there is one
  let log, end = true; // the talk stays at its end while it grows
  $effect.pre(() => { A; ui.steps; if (log) end = log.scrollHeight - log.scrollTop - log.clientHeight < 60; });
  $effect(() => { A; ui.steps; if (end) log.scrollTop = log.scrollHeight; });
</script>

{#snippet ic(d)}<svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path {d} /></svg>{/snippet}
<div id="chatlog" bind:this={log}>
  {#if view === "prompts"}
    <Prompts {about} onchat={() => (view = "talk")} />
  {:else if view === "chats"}
    {#each chats as c (c.id)}
      <div class="chatrow"><button class="grow" title={c.title} onclick={() => toChat({ open: c.id })}>{c.title}</button><small>{c.turns}</small>
        <button class="tx" aria-label="Delete this chat" title="Delete" onclick={() => chatsDo({ remove: c.id })}>×</button></div>
    {:else}<div class="empty">None yet.</div>{/each}
  {:else if !canAsk()}
    <div class="empty">No Claude Code on this computer, and no Groq key.</div>
  {:else if !A.turns.length || ui.fresh}
    <div class="chips">{#each app.Prompts as p (p.id)}<button class="tx" title={p.text} onclick={() => ask(p.text)}>{p.title}</button>{/each}</div>
  {:else}
    {#each A.turns as t, i}
      {@const live = A.running && i === A.turns.length - 1}
      {@const all = ui.steps === i}
      {@const left = t.ops.filter(id => P.ops.some(o => o.id === id))}
      <div class="turn">
        <div class="ask"><button class="ib keepit" aria-label="Keep this prompt" title="Keep this prompt" onclick={() => keepPrompt(t.prompt)}>{@render ic(I.keep)}</button>{t.prompt}{#if t.range}<small class="mono">{clock(ax(t.range[0]))} to {clock(ax(t.range[1]))}</small>{/if}</div>
        {#if t.steps.length}<button class="tx" aria-pressed={all} title="What it did" onclick={() => (ui.steps = all ? -1 : i)}>{t.steps.length} {t.steps.length > 1 ? "steps" : "step"}</button>{/if}
        {#each all ? t.steps : live ? t.steps.slice(-4) : [] as x}<div class="st {x.kind === 'run' ? 'mono' : 'say'}" title={x.text}>{x.text.replace(/ --session \S+/g, "")}</div>{/each}
        {#if live}<div class="st">Working</div>{/if}
        {#if t.reply && !t.error}<div class="reply">{@html rich(t.reply)}</div>{/if}
        {#if t.error}<div class="reply bad">{t.error.split("\n")[0]}</div>{:else if t.stopped}<div class="st">Stopped.</div>{/if}
        {#if t.ops.length}
          <div class="foot"><span class="grow">{left.length ? edits(left.length) : edits(t.ops.length) + ", undone"}</span>
            {#if left.length}<button class="tx" onclick={() => change("/api/undo", { ids: t.ops })}>Undo {left.length > 1 ? "them" : "it"}</button>{/if}</div>
        {/if}
      </div>
    {/each}
  {/if}
</div>
<div class="composer">
  {#if about?.()?.motion}<div class="scope"><span>About <span class="mono">{about().motion}</span></span></div>
  {:else if about?.()}<div class="scope"><span>About <span class="mono">{about().id}</span> at {about().at} s{about().layer ? ", layer " + about().layer : ""}</span></div>
  {:else if pickOn()}
    <div class="scope"><button class="tx" aria-pressed={scoped} onclick={() => (ui.noScope = !ui.noScope)}>{scoped ? "About the selection" : "About all of it"}</button>
      {#if scoped}<span class="mono">{clock(ax(ui.pick[0]))} to {clock(ax(ui.pick[1]))}</span>{/if}</div>
  {/if}
  <textarea id="askbox" bind:this={box} rows="2" placeholder="Ask" aria-label="Ask" disabled={!canAsk()} bind:value={ui.draft}
    onkeydown={e => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); ask(); } }}></textarea>
  <div class="foot">
    <button class="ib" aria-label="New chat" title="New chat. This one is kept among the chats." disabled={!A?.turns.length || !!job?.running} onclick={() => toChat({ new: true })}>{@render ic(I.plus)}</button>
    <button class="ib" aria-label="Chats" title="Chats" aria-pressed={view === "chats"} disabled={!!job?.running} onclick={showChats}>{@render ic(I.chats)}</button>
    <button class="ib" aria-label="Prompts" title="Prompts" aria-pressed={view === "prompts"} onclick={() => (view = view === "prompts" ? "talk" : "prompts")}>{@render ic(I.prompts)}</button>
    <button class="ib" aria-label="Keep as a prompt" title="Keep what is written as a prompt" disabled={!ui.draft.trim()} onclick={() => keepPrompt(ui.draft)}>{@render ic(I.keep)}</button>
    <span class="grow"></span>
    <select class="model" aria-label="Model" title="Who answers. Sonnet is quick and enough for most; Opus thinks harder and costs more. The Groq models need no Claude Code: weaker at a first edit and at finding shorts, and they cannot look at frames." value={theModel()} onchange={e => (ui.model = e.target.value)}>
      {#if A?.claude}<option value="sonnet">Sonnet</option><option value="opus">Opus</option><option value="haiku">Haiku</option>{/if}
      {#each groqModels() as m}<option value={"groq:" + m}>{m.split("/").pop()}</option>{/each}</select>
    <button class="btn small primary ib" id="send" aria-label="Send" title="Send (Enter)" disabled={!canAsk() || !!job?.running} onclick={() => ask()}>{@render ic(I.send)}</button></div>
</div>
