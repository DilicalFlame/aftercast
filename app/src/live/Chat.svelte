<script>
  // The chat, newest at the bottom, and a line to write in it. In a rehearsal you are the viewers.
  import { tick, untrack } from "svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import { say, shell } from "../shell/shell.svelte.js";
  import { L, by, stamp, tell, viewer } from "./live.svelte.js";
  let v = $derived(L.v), pretend = $derived(v.kind === "rehearse");
  let box = $state(), text = $state(""), only = $state(null), finding = $state(false), find = $state(""), stuck = $state(true);
  let all = $derived(v.chat.filter(m => (!only || m.author_channel_id === only.id) && (!find || (m.text + " " + m.author_name).toLowerCase().includes(find.toLowerCase()))));
  const COLOURS = ["sky", "rose", "moss", "marigold"];
  const colour = m => m.is_owner || shell.look.plain ? "var(--dim)" : `var(--${COLOURS[[...m.author_channel_id].reduce((a, c) => a * 31 + c.charCodeAt(0) | 0, 7) & 3]}-text)`;
  const who = m => m.is_owner ? "You" : m.author_name.replace(/^@/, "");
  // Follows the newest, unless you scrolled back to read.
  $effect(() => { all.length; if (untrack(() => stuck)) tick().then(() => box && (box.scrollTop = box.scrollHeight)); });
  function send(e) {
    e.preventDefault();
    const t = text.trim(); if (!t) return;
    if (pretend) viewer(NAMES[n++ % NAMES.length], t); else tell("say", { text: t });
    text = ""; stuck = true;
  }
  const NAMES = ["ana", "bob", "cy", "dan", "eve"], ASKS = ["what font is that?", "why rust over go for this?", "how long have you been coding?", "can you show the config file?"];
  let n = 0;
  const ask = () => viewer(NAMES[n % 5], "!q " + ASKS[n++ % 4]);
  const superchat = () => viewer(NAMES[n++ % 5], "keep it up!", { amount: "₹100.00" });
  const join = () => viewer(NAMES[n++ % 5], "just joined", { role: "member" });
  const wrote = m => v.state.questions.find(q => q.author_id === m.author_channel_id && m.text.includes(q.text) && q.state === "open");
  function on(e, m) {
    const q = wrote(m), name = who(m);
    menu(e, [
      q ? ["Show on the stream", () => tell("question", { qid: q.qid, action: "show" })] : null,
      m.is_owner ? null : [`Answer ${name}`, () => { text = `@${name} `; box.parentElement.querySelector("form input").focus(); }],
      ["Mark this moment", () => tell("mark", { label: `${name}: ${m.text}`.slice(0, 80), pressed_at: m.t_received, ...by })],
      null,
      m.is_owner ? undefined : only ? ["Everybody again", () => (only = null)] : [`Everything ${name} wrote`, () => (only = { id: m.author_channel_id, name })],
      ["Copy", () => navigator.clipboard.writeText(m.text).then(() => say("Copied"))],
      ...(m.is_owner ? [] : [null, ["Take the message away", () => tell("remove_message", { id: m.id })], [`Quiet ${name} for 5 minutes`, () => tell("block", { channel_id: m.author_channel_id, seconds: 300 })], [`Block ${name}`, () => tell("block", { channel_id: m.author_channel_id }), { bad: true }]]),
    ].filter((x, i, a) => x !== undefined && !(x === null && (i === 0 || a[i - 1] == null))));
  }
</script>

<section>
  <div class="head">{#if finding}<!-- svelte-ignore a11y_autofocus --><input class="txt" autofocus placeholder="Find in the chat" aria-label="Find in the chat" bind:value={find} onkeydown={e => e.key === "Escape" && ((find = ""), (finding = false))} onblur={() => !find && (finding = false)}>
    {:else}<h2>{only ? only.name : "Chat"}</h2>{/if}
    {#if only || find}<button class="tool" title="Everybody again" aria-label="Everybody again" onclick={() => { only = null; find = ""; finding = false; }}><Icon name="close" size={16} /></button>{:else}<button class="tool" title="Find in the chat" aria-label="Find in the chat" onclick={() => (finding = true)}><Icon name="search" size={17} /></button>{/if}</div>
  <div class="msgs" bind:this={box} role="log" onscroll={() => (stuck = box.scrollHeight - box.scrollTop - box.clientHeight < 40)}>
    {#each all as m (m.id)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="m" oncontextmenu={e => on(e, m)}><b style:color={colour(m)} title={m.author_name}>{who(m)}</b><p class:cmd={m.text.startsWith("!")}>{#if m.amount}<mark>{m.amount.replace(/\.00$/, "")}</mark>{/if}{m.text}</p><button class="tool" title="More" aria-label="More about this message" onclick={e => on(e, m)}><Icon name="more" size={16} /></button></div>
    {:else}<p class="none">{find ? "Nothing found" : v.kind === "live" && !v.live_since ? "The chat shows here" : "Nobody wrote yet"}</p>{/each}
  </div>
  {#if !stuck}<button class="newest" onclick={() => { stuck = true; box.scrollTop = box.scrollHeight; }}><Icon name="down" size={15} />Newest</button>{/if}
  {#if pretend}<div class="play"><b>Play the viewers</b><div><button onclick={ask}><Icon name="chat" size={16} />Ask</button><button onclick={superchat}><Icon name="heart" size={16} />Super Chat</button><button onclick={join}><Icon name="plus" size={16} />Join</button></div></div>{/if}
  <form onsubmit={send}><input aria-label={pretend ? "Write as a viewer" : "Say something to chat"} placeholder={pretend ? "Write as a viewer" : "Say something to chat"} maxlength="200" bind:value={text} autocomplete="off"><button class="tool" title="Send" aria-label="Send" disabled={!text.trim()}><Icon name="send" size={18} /></button></form>
</section>

<style>
  section { display: flex; flex-direction: column; min-height: 0; min-width: 0; padding: 2px 0 0 4px; position: relative; }
  .head { display: flex; align-items: center; justify-content: space-between; height: 38px; gap: 6px; padding: 0 0 0 12px; flex: none; } h2 { font-size: 22px; } .head .txt { height: 36px; }
  .msgs { flex: 1; min-height: 0; overflow: auto; padding: 8px 0; scrollbar-gutter: stable; }
  .m { position: relative; display: grid; grid-template-columns: 84px 1fr; gap: 13px; padding: 5px 6px; border-radius: 10px; } .m:hover { background: var(--panel); } .m b { text-align: right; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .m p { overflow-wrap: anywhere; user-select: text; font-weight: 500; } .cmd { color: var(--dim); }
  .m .tool { position: absolute; right: 4px; top: 2px; width: 28px; height: 26px; border-radius: 8px; background: var(--raised); opacity: 0; } .m:hover .tool, .m .tool:focus-visible { opacity: 1; }
  mark { background: var(--marigold); color: var(--on-marigold); border-radius: 8px; padding: 2px 9px; font-weight: 700; font-size: 13.5px; margin-right: 10px; }
  .none { color: var(--dim); padding: 8px 12px; }
  .newest { position: absolute; bottom: 64px; left: 50%; transform: translateX(-50%); height: 34px; padding: 0 14px 0 10px; border-radius: 17px; background: var(--text); color: var(--page); font-weight: 600; font-size: 14px; display: flex; align-items: center; gap: 7px; }
  form { display: flex; align-items: center; height: 48px; border-radius: 16px; background: var(--panel); padding: 0 6px 0 14px; flex: none; } form:focus-within { box-shadow: inset 0 0 0 2px var(--marigold); } form input { flex: 1; min-width: 0; border: 0; background: none; outline: none; font-weight: 500; user-select: text; } 
  .play { background: var(--panel); border-radius: 18px; padding: 12px 14px; margin-bottom: 8px; } .play b { font-size: 14px; } .play div { display: flex; gap: 6px; margin-top: 8px; } .play button { height: 36px; padding: 0 13px; border-radius: 12px; background: var(--raised); font-weight: 600; font-size: 14px; display: flex; align-items: center; gap: 8px; white-space: nowrap; } .play button:hover { background: var(--hover); }
</style>
