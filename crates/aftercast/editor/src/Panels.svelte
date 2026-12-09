<script>
  // Panels in a column, as in a paint program. A panel folds at a click on its bar, is
  // dragged by the bar to another place, and is hidden or brought back from the menu (the
  // dots, or a right click). How they are left is remembered.
  import { menu } from "./pop.js";
  let { name, panels } = $props(); // [{ id, title, body, on, toggle, grow, shut }]: `toggle` puts a switch on the bar
  // svelte-ignore state_referenced_locally
  const KEY = "panels:" + name;
  // svelte-ignore state_referenced_locally
  let st = $state({ order: [], shut: panels.filter(p => p.shut).map(p => p.id), hidden: [] }); // `shut`: folded until it is opened
  try { Object.assign(st, JSON.parse(localStorage.getItem(KEY)) ?? {}); } catch {}
  const keep = () => localStorage.setItem(KEY, JSON.stringify(st));
  let ids = $derived([...st.order.filter(id => panels.some(p => p.id === id)), ...panels.map(p => p.id).filter(id => !st.order.includes(id))]);
  let list = $derived(ids.map(id => panels.find(p => p.id === id)).filter(p => !st.hidden.includes(p.id)));
  const flip = (k, id) => { st[k] = st[k].includes(id) ? st[k].filter(x => x !== id) : [...st[k], id]; keep(); };
  let held = $state(""), over = $state("");
  function drop(before) {
    if (held && held !== before) { const o = ids.filter(id => id !== held); o.splice(before ? o.indexOf(before) : o.length, 0, held); st.order = o; keep(); }
    held = over = "";
  }
  function more(e, id) {
    e.preventDefault(); e.stopPropagation();
    menu(e, [id && ["Hide", () => flip("hidden", id)], "-",
      ...panels.map(p => [(st.hidden.includes(p.id) ? "Show " : "Hide ") + p.title, () => flip("hidden", p.id)]),
      "-", ["As at first", () => { st.order = []; st.shut = []; st.hidden = []; keep(); }]]);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="panels" ondragover={e => { if (held) { e.preventDefault(); over = "end"; } }} ondrop={e => { e.preventDefault(); drop(""); }} ondragend={() => (held = over = "")}>
  {#each list as p (p.id)}
    {@const open = !st.shut.includes(p.id)}
    <section class="pn" class:grow={p.grow && open} class:before={over === p.id} data-panel={p.id}>
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <header draggable="true" title="Click to fold, drag to move" onclick={() => flip("shut", p.id)} oncontextmenu={e => more(e, p.id)}
        ondragstart={e => { held = p.id; e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", p.id); }}
        ondragover={e => { if (held) { e.preventDefault(); e.stopPropagation(); over = p.id; } }} ondrop={e => { e.preventDefault(); e.stopPropagation(); drop(p.id); }}>
        <i class="chev" class:open></i><b>{p.title}</b><span class="grow"></span>
        {#if p.toggle}<button class="switch" role="switch" aria-checked={!!p.on} aria-label={p.title} onclick={e => { e.stopPropagation(); p.toggle(); }}></button>{/if}
        <button class="tx" aria-label="Panels" title="Hide, or bring back a panel" onclick={e => more(e, p.id)}>⋯</button>
      </header>
      {#if open && (!p.toggle || p.on)}<div class="pnbody">{@render p.body()}</div>{/if}
    </section>
  {/each}
  {#if list.length < panels.length}<button class="tx back" onclick={e => more(e)}>{panels.length - list.length} hidden</button>{/if}
</div>
