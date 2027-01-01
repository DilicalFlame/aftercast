<script>
  // The keys of every action: a picture of the keyboard with what each key does, and a list to
  // find one in and change it. Two actions in one place cannot have the same key.
  import { loadActions, setKey, setKeys, table } from "../ui/actions.svelte.js";
  import { BOARD, named, pressed } from "../ui/keys.js";
  import { fail } from "../shell/shell.svelte.js";
  import Choose from "../ui/Choose.svelte";
  import Icon from "../ui/Icon.svelte";

  const PLACES = [["video", "The video"], ["clip", "A clip in hand"], ["pick", "A stretch chosen"], ["cut", "A cut that is open"], ["viewer", "A file looked at"], ["words", "The words"], ["check", "Check"], ["shorts", "Shorts"], ["motion", "Motion"], ["live", "While you stream"], ["record", "While you record"], ["player", "The player"], ["overlays", "Overlays"], ["library", "Library"], ["app", "Everywhere"]];
  // With a clip or a stretch in hand, the keys of the whole video go on working.
  const UNDER = { clip: "video", pick: "video", words: "video", check: "video" };
  loadActions().catch(fail);
  let T = $derived(table()), place = $state("video"), held = $state([]), q = $state("");
  let hearing = $state(null), want = $state.raw(null); // the action whose key is being pressed; { a, key, by } when it is taken
  const mods = ["ctrl", "alt", "shift"];
  let here = $derived([place, UNDER[place], place === "app" ? null : "app"].filter(Boolean));
  const at = key => { const k = mods.filter(m => held.includes(m)).map(m => m + "+").join("") + key; for (const p of here) { const a = T.actions.find(a => a.in.includes(p) && a.keys.includes(k)); if (a) return a; } };
  let words = $derived(q.toLowerCase().split(/\s+/).filter(Boolean));
  let list = $derived(T.actions.filter(a => (words.length ? words.every(w => `${a.words} ${a.find} ${a.group} ${a.keys.map(named).join(" ")}`.toLowerCase().includes(w)) : a.in.includes(place))));
  let groups = $derived([...new Set(list.map(a => a.group))].map(g => [g, list.filter(a => a.group === g)]));
  const change = (a, keys, swap) => setKey(a.id, keys, swap).then(() => (want = null), fail);
  function press(e) {
    if (!hearing) return;
    e.preventDefault(); e.stopPropagation();
    const key = pressed(e)[0], a = hearing; if (!key) return; // Ctrl alone is waited with
    hearing = null;
    if (a.keys[0] === key) return;
    const by = T.actions.find(o => o.id !== a.id && o.keys.includes(key) && o.in.some(p => a.in.includes(p)));
    if (by) want = { a, key, by }; else change(a, [key]);
  }
</script>

<svelte:window onkeydowncapture={press} onpointerdowncapture={e => { if (!e.target.closest(".k")) hearing = null; }} />
<section class="panel">
  <div class="top">
    <Choose label="Where" value={place} options={PLACES} pick={p => (place = p)} />
    <span class="grow"></span>
    <span class="chips" role="group" aria-label="Set of keys">{#each [["before", "Aftercast"], ["premiere", "Like Premiere Pro"]] as [id, name]}<button aria-pressed={T.set === id} title={T.own.length && T.set !== id ? "The keys you changed go back to those of this set" : null} onclick={() => T.set !== id && setKeys(id).catch(fail)}>{name}</button>{/each}</span>
  </div>
  <div class="board">
    {#each BOARD as row}<div>{#each row as [key, wide = 1]}
      {@const mod = mods.includes(key)}{@const a = key && !mod ? at(key) : null}
      <button style:flex={wide} class:on={mod && held.includes(key)} class:full={a} class:mod aria-pressed={mod ? held.includes(key) : undefined} disabled={!key} title={a?.words}
        onclick={() => { if (mod) held = held.includes(key) ? held.filter(m => m !== key) : [...held, key]; else q = a ? a.words : ""; }}>{#if key}<b>{named(key)}</b>{#if a}<small>{a.words}</small>{/if}{/if}</button>
    {/each}</div>{/each}
  </div>
</section>
<section class="panel list">
  <label><Icon name="search" size={18} /><input bind:value={q} placeholder="Find what to do, or a key" aria-label="Find an action" spellcheck="false" onkeydown={e => { if (e.key === "Escape") q = ""; }}></label>
  {#each groups as [group, all] (group)}
    <h3>{group}</h3>
    <div class="rows">{#each all as a (a.id)}
      <div class="row">
        {#if want?.a.id === a.id}<span class="taken" title={want.by.words}><b>{named(want.key)}</b> is {want.by.words}</span><button class="btn next" onclick={() => change(a, [want.key], true)}>Swap</button><button class="btn" onclick={() => (want = null)}>Leave it</button>
        {:else}
          <span title={a.words}>{a.words}</span>
          {#if T.own.includes(a.id)}<button class="tool" title="Put it back" aria-label="Put it back" onclick={() => change(a, null, true)}><Icon name="undo" size={16} /></button>{/if}
          <button class="k" class:hearing={hearing?.id === a.id} title="Press it, then the key you want" onclick={() => (hearing = hearing?.id === a.id ? null : a)}>{hearing?.id === a.id ? "Press a key" : a.keys.length ? a.keys.map(named).join(", ") : "None"}</button>
        {/if}
      </div>
    {/each}</div>
  {:else}<p class="none">Nothing is called that</p>{/each}
</section>

<style>
  section { padding: 16px 20px 20px; margin-bottom: 16px; } .top { display: flex; align-items: center; margin-bottom: 14px; } .grow { flex: 1; }
  .board { display: grid; gap: 5px; } .board div { display: flex; gap: 5px; }
  .board button { min-width: 0; height: 52px; padding: 6px 7px; border-radius: 10px; background: var(--page); display: flex; flex-direction: column; align-items: flex-start; justify-content: space-between; text-align: left; overflow: hidden; color: var(--faint); }
  .board button:disabled { opacity: .5; } .board .full { background: var(--raised); color: var(--text); } .board button:hover:enabled { background: var(--hover); } .board .on { background: var(--marigold); color: var(--on-marigold); }
  .board b { font-size: 13px; font-weight: 600; white-space: nowrap; } .board small { width: 100%; font-size: 11px; line-height: 1.15; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list label { display: flex; align-items: center; gap: 11px; height: 44px; padding: 0 15px; border-radius: 15px; background: var(--page); color: var(--dim); } label:focus-within { box-shadow: 0 0 0 2px var(--marigold); } input { flex: 1; min-width: 0; border: 0; background: none; outline: 0; color: var(--text); font: 500 15.5px var(--ui); }
  h3 { font-size: 18px; margin: 20px 4px 4px; } .rows { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: 40px; }
  .row { height: 44px; display: flex; align-items: center; gap: 6px; padding-left: 4px; font-weight: 500; } .row > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .k { min-width: 84px; height: 32px; min-height: 0; padding: 0 12px; border-radius: 9px; background: var(--raised); font-weight: 600; font-size: 13.5px; white-space: nowrap; } .k:hover { background: var(--hover); } .hearing { background: var(--marigold) !important; color: var(--on-marigold); }
  .row .btn { height: 32px; padding: 0 12px; border-radius: 9px; font-size: 13.5px; } .tool { width: 32px; height: 32px; } .none { color: var(--dim); padding: 24px 4px; }
  @media (max-width: 1180px) { .rows { grid-template-columns: minmax(0, 1fr); } .board small { display: none; } .board button { height: 38px; } }
</style>
