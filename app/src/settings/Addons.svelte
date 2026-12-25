<script>
  // The add-ons: on or off, their settings, a new one from a folder, and what it asks for first.
  import { api, pathsOf } from "../lib/api.js";
  import { L, tell } from "../live/live.svelte.js";
  import { fail, go, say } from "../shell/shell.svelte.js";
  import Dialog from "../ui/Dialog.svelte";
  import Icon from "../ui/Icon.svelte";
  import { menu } from "../ui/Menu.svelte";
  import Switch from "../ui/Switch.svelte";
  let { on } = $props();
  let list = $state.raw(null), asks = $state.raw(null), going = $state.raw(null), busy = $state(false), over = $state(false);
  const take = l => { list = l; if (L.stands.up) tell("reload"); };
  $effect(() => { if (on) api("/api/addons").then(l => (list = l), fail); });

  const ICONS = [[/clock|time/i, "clock"], [/music|sound|song/i, "music"], [/duck|quack|sleep/i, "heart"], [/welcome|hello|viewer/i, "user"], [/weather|sun/i, "sun"], [/chat|word/i, "chat"]];
  const icon = a => ICONS.find(([is]) => is.test(a.id + " " + a.text))?.[1] ?? "plug";
  // What it may hear of the stream, in words.
  const HEARS = { now: "what you do now", command: "chat commands", tally: "how often viewers say something", welcome: "who is new in the chat", question: "the question you show", chapters: "chapters", toast: "messages on the stream", keys: "the keys you press", captions: "your captions", brb: "breaks", latency: "the delay", alert: "Super Chats", starting: "the start", status: "the status bar", system: "how long this computer and the stream are on" };
  const hears = a => a.reads.map(r => HEARS[r] ?? r).join(", ");
  const uses = a => (a.network.length ? "Goes online" : a.reads.length ? "Hears " + hears(a) : "Shows on the stream");
  const cap = t => t[0].toUpperCase() + t.slice(1);

  async function look(path) {
    if (!path) return;
    try { asks = { ...(await api("/api/addons/look?" + new URLSearchParams({ path }))), path }; } catch (e) { fail(e); }
  }
  const choose = () => api("/app/folder", {}).then(g => look(g.path), fail);
  async function drop(e) { over = false; if (!e.dataTransfer.files.length) return; e.preventDefault(); try { look((await pathsOf(e.dataTransfer.files))[0]); } catch (x) { fail(x); } }
  async function add() {
    busy = true;
    try { take(await api("/api/addons/look", { path: asks.path })); say(`${asks.name} is added`); asks = null; } catch (e) { fail(e); }
    busy = false;
  }
  const turn = (a, on) => api("/api/addons/on", { id: a.id, on }).then(take, fail);
  async function away() { const a = going; going = null; try { take(await api("/api/addons/remove", { id: a.id })); say(`${a.name} is gone`); } catch (e) { fail(e); } }
  const more = (e, a) => menu(e, [["Settings", () => go("overlays/main/" + a.id), { icon: "gear" }], null, ["Take it away", () => (going = a), { icon: "trash", bad: true }]]);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="drop" class:over ondragover={e => { e.preventDefault(); over = true; }} ondragleave={() => (over = false)} ondrop={drop}>
  <div class="head"><div><h2>Add-ons</h2><p>Small extras for the stream. Yours to add, and yours to stop.</p></div><button class="btn raised" onclick={choose}><Icon name="folder" size={18} />Add from a folder</button></div>
  {#if list?.length}
    <div class="grid">
      {#each list as a (a.id ?? a.name)}
        {#if a.bad}<article class="bad"><header><Icon name="warn" size={24} /></header><h3>{a.name}</h3><p title={a.bad}>It cannot be read: {a.bad}</p><footer><span></span><button class="tool" title="Show the folder" aria-label="Show the folder" onclick={() => api("/api/prefs/open", { what: "addons" }).catch(fail)}><Icon name="folder" size={18} /></button></footer></article>
        {:else}
          <article class:off={!a.on} oncontextmenu={e => more(e, a)}>
            <header><Icon name={icon(a)} size={24} /><Switch hidden label={a.name} on={a.on} set={v => turn(a, v)} /></header>
            <h3>{a.name}</h3><p title={a.text}>{a.text}</p>
            <footer><span title={a.author ? "By " + a.author + ", version " + a.version : null}>{uses(a)}</span><button class="tool" title="More" aria-label="More about {a.name}" onclick={e => more(e, a)}><Icon name="more" size={18} /></button></footer>
          </article>
        {/if}
      {/each}
    </div>
  {:else if list}
    <button class="none" onclick={choose}><Icon name="plug" size={30} /><b>Drop an add-on here</b>A folder or a zip. It is asked about before it starts.</button>
  {/if}
  {#if list?.length}<small class="end">New ones are asked about before they start. <a href="https://github.com/DilicalFlame/aftercast/blob/main/docs/plugins/getting-started.md" target="_blank" rel="noreferrer">How to make one</a></small>{/if}
</div>

{#snippet asked(i, name, text, warm)}<li><span class:warm><Icon name={i} size={21} /></span><div><b>{name}</b>{text}</div></li>{/snippet}

{#if asks}
  <Dialog label="Add {asks.name}" width={720} close={() => (asks = null)}>
    <div class="ask">
      <h2>{asks.here ? "Update" : "Add"} {asks.name}?</h2><p>{asks.text || asks.path}{asks.author ? ` By ${asks.author}.` : ""}</p>
      <ul>
        {#if asks.reads.length}{@render asked("eye", "See what happens on the stream", cap(hears(asks)))}{/if}
        {#if asks.audio}{@render asked("vol", "Play sounds", "Heard on the stream")}{/if}
        {#if asks.media.length}{@render asked("music", "Play from your folders", asks.media.join(", "))}{/if}
        {#if asks.network.length}{@render asked("globe", "Go online", "Only to " + asks.network.join(", "), true)}{/if}
        {#if asks.instead}{@render asked("swap", "Take the place of an overlay", `The ${asks.id} that comes with Aftercast`)}{/if}
        {@render asked("folder", "Its own files", "Nothing else on this computer")}
      </ul>
      <div class="foot"><small>{asks.here ? "Its settings stay as they are." : "It can be turned off any time."}</small><button class="btn raised bare" onclick={() => (asks = null)}>Not now</button><button class="btn next bare" disabled={busy} onclick={add}>{asks.here ? "Update it" : "Add it"}</button></div>
    </div>
  </Dialog>
{/if}
{#if going}
  <Dialog label="Take {going.name} away" width={520} close={() => (going = null)}>
    <div class="ask"><h2>Take {going.name} away?</h2><p>Its settings go too. To only stop it, turn it off.</p>
      <div class="foot"><small></small><button class="btn raised bare" onclick={() => (going = null)}>Keep it</button><button class="btn stop bare" onclick={away}>Take it away</button></div></div>
  </Dialog>
{/if}

<style>
  .drop { min-height: 70vh; border-radius: 26px; } .over { box-shadow: 0 0 0 3px var(--marigold); }
  .head { display: flex; align-items: flex-start; justify-content: space-between; margin-bottom: 22px; } .head h2 { font-size: 32px; } .head p { color: var(--dim); margin-top: 6px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 16px; }
  article { background: var(--panel); border-radius: 26px; padding: 22px 22px 14px; height: 200px; display: flex; flex-direction: column; } header { display: flex; justify-content: space-between; align-items: center; height: 26px; margin-bottom: 18px; }
  h3 { font-size: 22px; } article p { color: var(--dim); font-size: 15px; margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; } .off h3, .off header > :global(svg) { color: var(--dim); } .bad header { color: var(--red); }
  footer { margin-top: auto; display: flex; align-items: center; } footer span { flex: 1; min-width: 0; color: var(--dim); font-size: 13.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } footer .tool { margin-right: -8px; }
  .none { width: 100%; height: 280px; border: 1.5px dashed var(--faint); border-radius: 26px; color: var(--dim); display: flex; flex-direction: column; align-items: center; justify-content: center; } .none b { color: var(--text); font: 700 24px var(--head); margin: 14px 0 6px; } .none:hover { background: var(--panel); } .none :global(svg) { color: var(--marigold-text); }
  .end { display: block; color: var(--dim); font-size: 14px; margin: 22px 4px; } a { color: var(--text); }
  .ask { padding: 28px 32px; } .ask h2 { font-size: 32px; padding-right: 50px; } .ask p { color: var(--dim); margin: 6px 0 22px; overflow-wrap: anywhere; } ul { display: grid; gap: 8px; margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: center; gap: 20px; min-height: 68px; padding: 10px 20px; border-radius: 18px; background: var(--raised); color: var(--dim); font-size: 14.5px; } li b { display: block; font-size: 16.5px; font-weight: 600; color: var(--text); } li > span { color: var(--text); } li .warm { color: var(--marigold-text); }
  .foot { display: flex; align-items: center; gap: 8px; margin-top: 28px; } .foot small { flex: 1; color: var(--dim); font-size: 14px; }
</style>
