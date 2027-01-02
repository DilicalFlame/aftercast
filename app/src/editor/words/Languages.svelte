<script>
  // The languages the words are in: one is shown beside the lines, more are made, and their
  // captions go to YouTube after a yes.
  import { app, start } from "../core.svelte.js";
  import { beside, byClaude, langs, make, nameOf, remove, setBy, showBeside, toYouTube } from "../languages.svelte.js";
  import { menu } from "../pop.js";
  import Dialog from "../../ui/Dialog.svelte";
  import Icon from "../../ui/Icon.svelte";
  import Switch from "../../ui/Switch.svelte";
  let busy = $derived(app.job?.running && app.job.kind === "translate"), now = $derived(beside());
  const add = e => menu(e, langs.all.filter(l => l[0] !== langs.said && !langs.made.some(m => m.code === l[0])).map(([code, name]) => [name, () => make(code)]), { under: e.currentTarget });
  let claude = $state(byClaude());
  const by = on => { claude = on; setBy(on); };
  const more = e => menu(e, [
    app.A?.claude && ["By Claude", () => by(true), null, claude], ["By the model that reads the transcript", () => by(false), null, !claude], "-",
    langs.video && ["Captions to YouTube", ask], now && [`Take ${now.name} out`, () => remove(now.code)],
  ], { under: e.currentTarget });
  /* ---- to YouTube ---- */
  let send = $state.raw(null), codes = $state([]), sending = $state(false); // what sending would mean
  async function ask() { codes = [langs.said, ...langs.made.map(l => l.code)]; send = await toYouTube(codes); }
  async function tick(code, on) { codes = on ? [...codes, code] : codes.filter(c => c !== code); if (codes.length) send = (await toYouTube(codes)) ?? send; }
  async function go() { sending = true; const got = await toYouTube(codes, true); sending = false; if (got?.sent) send = null; }
</script>

<div class="langs">
  <div class="chips">
    <button aria-pressed={!now} title="As it is said" onclick={() => showBeside("")}>{nameOf(langs.said)}</button>
    {#each langs.made as l (l.code)}<button aria-pressed={now === l} onclick={() => showBeside(l.code)} title="Show it beside the lines">{l.name}{#if l.left}<small>{l.left}</small>{/if}</button>{/each}
    <button aria-label="One more language" title="One more language" disabled={app.job?.running} onclick={add}><Icon name="plus" size={17} />{langs.made.length ? "" : "Another language"}</button>
  </div>
  <button class="tool" aria-label="More about languages" title="More" onclick={more}><Icon name="more" size={18} /></button>
</div>
{#if now?.left}<div class="left"><span>{now.left} {now.left === 1 ? "line" : "lines"} new or changed</span><button class="quiet strong" disabled={app.job?.running} onclick={() => make(now.code)}>{busy ? "Translating" : "Translate"}</button></div>{/if}

{#if send}<Dialog label="Captions to YouTube" width={480} close={() => (send = null)}><div class="ask">
  <h2>Captions to YouTube</h2>
  <p>To <b class="say">{send.video || send.id}</b>, for everybody who watches it. One that has the language already gets these in its place.</p>
  <div>{#each [langs.said, ...langs.made.map(l => l.code)] as code}<Switch label={nameOf(code)} on={codes.includes(code)} set={on => tick(code, on)} />{/each}</div>
  <p class:red={send.cost > send.left}>{send.cost.toLocaleString()} of the {send.left.toLocaleString()} units YouTube allows you today.{send.cost > send.left ? " Too many: fewer languages, or tomorrow." : ""}</p>
  <div class="end"><button class="btn bare" onclick={() => (send = null)}>No</button><button class="btn next bare" disabled={sending || !codes.length || send.cost > send.left} onclick={go}>{sending ? "Sending" : `Yes, send ${codes.length}`}</button></div>
</div></Dialog>{/if}

<style>
  .langs { display: flex; align-items: center; gap: 4px; padding: 2px 14px 6px; } .chips { flex: 1; min-width: 0; } .chips button { height: 32px; padding: 0 13px; } .chips small { color: var(--marigold-text); } [aria-pressed="true"] small { color: inherit; }
  .left { display: flex; align-items: center; justify-content: space-between; padding: 0 14px 4px 24px; color: var(--dim); font-size: 14px; }
  .ask { padding: 28px; display: grid; gap: 14px; } .ask p { color: var(--dim); } .ask b { color: var(--text); font-weight: 600; } .ask .red { color: var(--red); } .end { display: flex; justify-content: flex-end; gap: 8px; }
</style>
