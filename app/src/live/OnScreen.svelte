<script>
  // What shows in the scene that is on, as buttons or as a list, like the scenes of OBS: lit while
  // it shows. Every scene has its own, more or fewer: keep it last in its column.
  import Icon from "../ui/Icon.svelte";
  import { editScene } from "../overlays/store.svelte.js";
  import { go } from "../shell/shell.svelte.js";
  import { menu } from "../ui/Menu.svelte";
  import { L, tell } from "./live.svelte.js";
  import { connected, parts } from "./scene.js";
  let { h = "" } = $props();
  let how = $state(localStorage.onscreen === "list" ? "list" : "grid"), most = $state(0);
  let all = $derived(L.v ? parts(L.v, tell) : []), shown = $derived(all.filter(p => p.on).length);
  // As tall as the fullest scene made it: a column scrolled down would jump up otherwise.
  $effect(() => { most = Math.max(most, all.length); });
  let tall = $derived(how === "grid" ? Math.ceil(most / 2) * 50 - 6 : most * 36);
  const more = (e, p) => menu(e, [[p.on ? "Hide it" : "Show it", p.flip, { icon: p.on ? "eyeoff" : "eye" }], ["Change it", () => { const s = L.v.state.scene ?? L.v.scenes.main; editScene(s); go(`overlays/${encodeURIComponent(s)}/${encodeURIComponent(p.id ?? p.name)}`); }, { icon: "note" }]]);
  const lay = to => { how = to; localStorage.onscreen = to; };
</script>

{#if L.v && connected(L.v)}
  <section>
    <header>{#if h}<h2>{h}</h2>{:else}<p>{shown} of {all.length} show</p>{/if}
      <button class="edit" title="Move, resize and add things in the overlay editor" onclick={() => editScene(L.v.state.scene ?? L.v.scenes.main)}><Icon name="note" size={15} />Edit scene</button>
      <div class="how" role="radiogroup" aria-label="Show them as">{#each [["grid", "Buttons"], ["list", "A list"]] as [id, name]}<button role="radio" aria-checked={how === id} title={name} aria-label={name} onclick={() => lay(id)}><Icon name={id} size={16} /></button>{/each}</div></header>
    <div class={how} style:min-height="{tall}px">
      {#each all as p (p.name)}<button role="switch" aria-checked={p.on} title="{p.name}: {p.on ? 'press to hide it' : 'press to show it'}" onclick={p.flip} oncontextmenu={e => more(e, p)}><Icon name={p.icon} size={17} /><span>{p.name}</span>{#if how === "list"}<Icon name={p.on ? "eye" : "eyeoff"} size={16} />{/if}</button>{/each}
    </div>
  </section>
{/if}

<style>
  section { flex: none; } header { display: flex; align-items: center; gap: 8px; height: 32px; margin-bottom: 8px; } h2, p { flex: 1; min-width: 0; white-space: nowrap; } h2 { font-size: 19px; } p { color: var(--dim); font-size: 14px; padding-left: 2px; }
  .edit { display: flex; align-items: center; gap: 7px; height: 32px; padding: 0 12px; border-radius: 10px; background: var(--raised); font-weight: 600; font-size: 14px; white-space: nowrap; } .edit:hover { background: var(--hover); }
  .how { display: flex; padding: 3px; border-radius: 10px; background: var(--panel); } .how button { width: 30px; height: 26px; border-radius: 7px; display: grid; place-items: center; color: var(--faint); } .how button:hover { color: var(--text); } .how [aria-checked="true"] { background: var(--raised); color: var(--text); }
  .grid, .list { display: grid; align-content: start; } .grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; } .list { grid-template-columns: minmax(0, 1fr); }
  [role="switch"] { display: flex; align-items: center; min-width: 0; text-align: left; font-weight: 600; color: var(--faint); transition: background .12s, color .12s; } [role="switch"]:hover { color: var(--text); } [role="switch"] > :global(svg) { flex: none; }
  span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .grid button { height: 44px; padding: 0 6px 0 10px; gap: 7px; border-radius: 14px; font-size: 13px; letter-spacing: -.012em; box-shadow: inset 0 0 0 1.5px var(--line); } .grid [aria-checked="true"] { background: var(--raised); color: var(--text); box-shadow: none; } .grid [aria-checked="true"]:hover { background: var(--hover); }
  .list button { height: 36px; padding: 0 10px; gap: 11px; border-radius: 10px; font-size: 14.5px; font-weight: 500; } .list button:hover { background: var(--panel); } .list [aria-checked="true"] { color: var(--text); }
</style>
