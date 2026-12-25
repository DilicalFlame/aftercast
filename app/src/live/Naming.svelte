<script>
  // One line to write: a chapter, a mark, a note, or the name. The moment is when it was asked
  // for, not when the writing is done.
  import { clock } from "../lib/time.js";
  import Dialog from "../ui/Dialog.svelte";
  import { L, at, by, tell } from "./live.svelte.js";
  import { plan } from "./times.js";
  let { what, t, close } = $props();
  const ASK = { chapter: ["New chapter", "What starts now?", "Start it"], mark: ["Mark this moment", "What was good?", "Mark it"], note: ["Note", "What should you remember?", "Write it down"], name: ["The name", "What viewers read first", "Use it"] };
  // svelte-ignore state_referenced_locally
  let v = $derived(L.v), text = $state(what === "name" ? L.v.title : "");
  let used = $derived(new Set(v.state.checkpoints.map(c => c.title.toLowerCase())));
  let next = $derived(what === "chapter" ? plan(v.outline).filter(p => !used.has(p.title.toLowerCase())).slice(0, 4) : []);
  let when = $derived(t ? at(v, t) : null);
  function keep(title = text) {
    title = title.trim();
    if (!title && what !== "mark") return;
    if (what === "chapter") tell("checkpoint", { title, pressed_at: t, ...by });
    else if (what === "mark") tell("mark", { label: title || null, pressed_at: t, ...by });
    else if (what === "note") tell("note", { text: title, pressed_at: t, ...by });
    else tell("title", { title });
    close();
  }
</script>

<Dialog label={ASK[what][0]} width={640} {close} plain>
  <form onsubmit={e => { e.preventDefault(); keep(); }}>
    <h2>{ASK[what][0]}</h2><label for="naming">{ASK[what][1]}</label>
    <!-- svelte-ignore a11y_autofocus -->
    <input id="naming" autofocus maxlength={what === "note" ? 500 : 100} bind:value={text} autocomplete="off" onfocus={e => e.target.select()}>
    {#if next.length}<div class="plan"><span>From your plan</span>{#each next as p}<button type="button" onclick={() => keep(p.title)}>{p.title}</button>{/each}</div>{/if}
    {#if when != null}<p>{what === "chapter" ? "Starts" : "Stays"} at {clock(when)}</p>{/if}
    <div class="foot"><button type="button" class="btn" onclick={close}>Never mind</button><button class="btn next" disabled={!text.trim() && what !== "mark"}>{ASK[what][2]}</button></div>
  </form>
</Dialog>

<style>
  form { padding: 28px 32px 26px; } h2 { font-size: 32px; } label { display: block; color: var(--dim); margin: 4px 0 12px; font-size: 16px; }
  input { width: 100%; height: 62px; border: 0; border-radius: 18px; background: var(--page); padding: 0 20px; font: 700 21px var(--ui); outline: 2.5px solid var(--marigold); user-select: text; }
  .plan { display: flex; flex-wrap: wrap; align-items: center; gap: 7px; margin-top: 18px; } .plan span { color: var(--dim); margin-right: 4px; } .plan button { height: 34px; min-height: 0; padding: 0 14px; border-radius: 17px; background: var(--raised); font-weight: 600; font-size: 14px; } .plan button:hover { background: var(--hover); }
  p { color: var(--dim); margin-top: 16px; } .foot { display: flex; justify-content: flex-end; gap: 6px; margin-top: 24px; }
</style>
