<script>
  // Who waits for you: questions, Super Chats and new members, one of them on the stream at most.
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { clock } from "../lib/time.js";
  import { L, since, tell } from "./live.svelte.js";
  let v = $derived(L.v), show = $state("all");
  let open = $derived(v.state.questions.filter(q => q.state === "open"));
  let up = $derived(v.state.questions.find(q => q.state === "shown"));
  const paid = q => q.support && q.support.kind !== "membership";
  let qs = $derived(open.filter(q => !q.support)), sc = $derived(open.filter(paid)), done = $derived(v.state.questions.filter(q => q.done_at).toReversed());
  let list = $derived(show === "q" ? qs : show === "s" ? sc : show === "done" ? done : [...sc, ...qs, ...open.filter(q => q.support && !paid(q))]);
  const act = (q, action) => tell("question", { qid: q.qid, action });
  const more = (e, q) => menu(e, [["Show on the stream", () => act(q, "show")], ["Answered", () => act(q, "answer")], null, ["Dismiss", () => act(q, "dismiss")]]);
  const thank = q => { tell("say", { text: `Thank you ${q.author.replace(/^@/, "")}!` }); act(q, "answer"); };
</script>

<section class="panel">
  <div class="head"><h2>Waiting for you</h2><b>{open.length}</b></div>
  <div class="chips">
    <button aria-pressed={show === "all"} onclick={() => (show = "all")}>All</button>
    <button aria-pressed={show === "q"} onclick={() => (show = "q")}>Questions<small>{qs.length || ""}</small></button>
    <button aria-pressed={show === "s"} onclick={() => (show = "s")}>Super Chats<small>{sc.length || ""}</small></button>
    <button aria-pressed={show === "done"} onclick={() => (show = "done")}>Done</button>
  </div>
  <div class="list">
    {#if up && show !== "done"}
      <div class="up"><span><i></i>On the stream, {clock(since(up.shown_at))}</span><strong>{up.text || up.support?.label}</strong><small>{up.author}{up.support ? `, ${up.support.label}` : ""}</small>
        <div><button class="btn next" onclick={() => act(up, "answer")}><Icon name="check" size={16} />Answered</button><button class="btn plain" onclick={() => act(up, "reopen")}>Take it down</button></div></div>
    {/if}
    {#each list as q, i (q.qid)}
      {#if show === "done"}<div class="less"><div><small>{q.author}{q.state === "dismissed" ? ", dismissed" : ""}</small><strong>{q.text || q.support?.label}</strong></div><button class="btn" onclick={() => act(q, "reopen")}>Bring back</button></div>
      {:else if up}<div class="less"><div><small class:next={paid(q)}>{q.author}{paid(q) ? `, ${q.support.label.replace(/\.00$/, "")}` : ""}</small><strong>{q.text || "joined as a member"}</strong></div><button class="btn raised" onclick={() => act(q, "show")}>Next</button></div>
      {:else if paid(q)}
        <div class="paid"><div><b>{q.support.label.replace(/\.00$/, "")}</b><small>{q.author}</small></div><strong>{q.text}</strong>
          <span><button class="show" onclick={() => act(q, "show")}>Show on stream</button><button class="thank" onclick={() => thank(q)}>Thank {q.author.replace(/^@/, "")}</button></span></div>
      {:else if q.support}<div class="less"><div><small>{q.author}</small><strong>joined as a member</strong></div><button class="btn" onclick={() => thank(q)}>Welcome</button></div>
      {:else if q === qs[0]}
        <div class="first"><div><small>{q.author}</small><small>#1 in line</small></div><strong>{q.text}</strong>
          <span><button class="btn next" onclick={() => act(q, "show")}>Show on stream</button><button class="btn" onclick={() => act(q, "answer")}><Icon name="check" size={16} />Answered</button><button class="btn" onclick={() => act(q, "dismiss")}>Dismiss</button></span></div>
      {:else}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="less" oncontextmenu={e => more(e, q)}><div><small>{q.author}</small><strong>{q.text}</strong></div><button class="tool" title="Show it, or put it away" aria-label="More" onclick={e => more(e, q)}><Icon name="more" size={18} /></button></div>{/if}
    {:else}{#if !up || show === "done"}<p>{show === "done" ? "What you answered is kept here" : "Nobody is waiting. Viewers ask with !q"}</p>{/if}{/each}
  </div>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; padding: 16px 12px 8px; } .head { display: flex; justify-content: space-between; padding: 0 8px 10px; } h2 { font-size: 22px; } .head b { font: 700 22px var(--head); color: var(--dim); }
  .chips button { height: 34px; padding: 0 13px; font-size: 14px; } .list { flex: 1; min-height: 0; overflow: auto; scrollbar-width: none; margin-top: 12px; display: flex; flex-direction: column; gap: 8px; }
  strong { font-size: 17px; font-weight: 700; line-height: 1.3; overflow-wrap: anywhere; user-select: text; } small { color: var(--dim); font-size: 13.5px; }
  .paid, .first, .up { border-radius: 20px; padding: 16px 14px 16px 18px; flex: none; }
  .paid { background: var(--marigold); color: var(--on-marigold); } .paid div { display: flex; justify-content: space-between; } .paid b { font: 700 38px/42px var(--head); } .paid small { color: inherit; font-weight: 700; font-size: 15px; margin-top: 10px; } .paid span, .first span, .up div { display: flex; flex-wrap: wrap; gap: 2px; margin-top: 14px; }
  .show, .thank { height: 42px; padding: 0 17px; border-radius: 14px; font-weight: 600; } .show { background: var(--on-marigold); color: var(--marigold); } .thank:hover { background: #0002; }
  .first { background: var(--raised); } .first div { display: flex; justify-content: space-between; margin-bottom: 6px; } .first .btn { height: 38px; padding: 0 12px; border-radius: 12px; font-size: 14.5px; } .first .btn:not(.next):hover { background: var(--hover); }
  .up { background: var(--text); color: var(--page); } .up > span { font-size: 14px; font-weight: 600; display: flex; align-items: center; gap: 9px; margin-bottom: 14px; } .up i { width: 9px; height: 9px; border-radius: 50%; background: var(--red); } .up strong { font-size: 22px; display: block; } .up small { color: inherit; } .plain { color: var(--page); } .plain:hover { background: #8884; color: var(--page); }
  .less { display: flex; align-items: center; gap: 10px; justify-content: space-between; padding: 9px 8px 9px 16px; border-radius: 14px; flex: none; } .less:hover { background: var(--raised); } .less small { display: block; } .less strong { font-size: 15.5px; } .less .btn { height: 36px; padding: 0 14px; border-radius: 12px; }
  p { color: var(--dim); padding: 10px 12px; }
</style>
