<script>
  // What is under the video on YouTube: as it is written, and as it reads with the chapters
  // and links filled in.
  import { onMount } from "svelte";
  import { api } from "../lib/api.js";
  import { clock, count } from "../lib/time.js";
  import { fail } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { L, tell, since } from "./live.svelte.js";
  let { close } = $props();
  let text = $state(null), kept = $state(""), reads = $state(false), box = $state();
  onMount(() => api("/engine/live/readme").then(r => (text = kept = r.text), fail));
  let v = $derived(L.v), n = $derived(v.description?.length ?? 0), live = $derived(v.kind === "live");
  const ASKED = "{% if questions_answered %}\n## Questions answered\n{% for q in questions_answered %}- {{ q.ts }} {{ q.author }}: {{ q.text }}\n{% endfor %}{% endif %}\n";
  const PUT = [["Chapters", "Kept up to date for you", "{{ chapters_block }}", "chapters_block"], ["Questions you answered", "With the time of each", ASKED, "questions_answered"],
    ["Your links", "From the series", '{% include "partials/links.md" %}', "partials/links.md"], ["How to support you", "From the series", '{% include "partials/support.md" %}', "partials/support.md"], ["What to type in chat", "The commands", '{% include "partials/commands.md" %}', "partials/commands.md"]];
  async function save() { if (text === kept || text == null) return true; try { await api("/engine/live/readme", { text }); kept = text; return true; } catch (e) { fail(e); return false; } }
  function put(what) { const a = box.selectionStart; text = text.slice(0, a) + what + text.slice(box.selectionEnd); }
  async function send() { if (await save()) { setTimeout(() => tell("sync"), 1200); close(); } } // the engine reads the file first
  let said = $derived(v.state.last_push ? `On YouTube since ${since(v.state.last_push[0]) < 60 ? "just now" : clock(since(v.state.last_push[0])) + " ago"}` : live ? "Not on YouTube yet" : "Not sent anywhere");
</script>

<Dialog label="The description" width={1100} close={() => save().then(close)}>
  <div class="d"><h2>The description</h2>
    <div class="chips" role="tablist"><button role="tab" aria-pressed={!reads} onclick={() => (reads = false)}>As you write it</button><button role="tab" aria-pressed={reads} onclick={() => save().then(() => (reads = true))}>As YouTube shows it</button></div>
    <div class="two">
      <div>{#if reads}<pre>{v.description ?? ""}</pre>{:else}<textarea bind:this={box} bind:value={text} spellcheck="false" aria-label="The description" onblur={save}></textarea>{/if}
        <p class:red={n > 5000 || v.render_error}>{v.render_error ?? `${n.toLocaleString("en-IN")} of 5,000`}</p></div>
      <aside><h3>Put in</h3>
        {#each PUT as [name, what, code, sign]}
          {@const there = text?.includes(sign)}
          <button class="put" disabled={there || reads || text == null} onclick={() => put(code)}><span><b>{name}</b><small>{there ? "In the text" : what}</small></span><Icon name={there ? "check" : "plus"} size={17} /></button>
        {/each}
        <p>{said}</p></aside>
    </div>
    <div class="foot"><button class="btn raised" onclick={() => save().then(close)}>Only save it</button>{#if live}<button class="btn next" disabled={!!v.render_error} onclick={send}><Icon name="live" size={18} />Send to YouTube</button>{/if}</div>
  </div>
</Dialog>

<style>
  .d { padding: 28px 32px 24px; } h2 { font-size: 32px; } .chips { margin: 16px -4px 14px; }
  .two { display: grid; grid-template-columns: 1fr 340px; gap: 32px; }
  textarea, pre { width: 100%; height: min(430px, calc(100vh - 330px)); margin: 0; border: 0; border-radius: 20px; background: var(--page); color: var(--text); padding: 20px 24px; font: 500 15px/1.6 var(--ui); resize: none; outline: none; white-space: pre-wrap; overflow: auto; overflow-wrap: anywhere; user-select: text; } textarea:focus { box-shadow: inset 0 0 0 2px var(--marigold); }
  p { color: var(--dim); font-size: 14px; margin-top: 10px; } h3 { font-size: 18px; margin-bottom: 10px; }
  .put { width: 100%; height: 52px; border-radius: 15px; background: var(--raised); display: flex; align-items: center; justify-content: space-between; padding: 0 16px; text-align: left; margin-bottom: 6px; } .put:not(:disabled):hover { background: var(--hover); } .put:disabled { opacity: 1; color: var(--dim); } .put small { display: block; color: var(--dim); font-size: 13px; } .put:disabled :global(svg) { color: var(--moss-text); }
  .foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 8px; }
</style>
