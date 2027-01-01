<script module>
  // items: [label, run, { key, bad, on, icon, check }], a text for a heading and null for a line
  // between. A list in place of `run` opens beside it. With `check` it is switched, and the menu
  // stays: `items` is then a function.
  let at = $state.raw(null), pressed = null;
  // The press that closes a menu comes before the click: on its own button that click is no wish
  // to open it again.
  addEventListener("pointerdown", () => (pressed = at?.by), true);
  export function menu(e, items, { under } = {}) {
    e.preventDefault(); e.stopPropagation();
    const by = e.type === "click" ? under ?? e.currentTarget : null, again = by && e.detail && by === pressed;
    pressed = null;
    if (again) return void (at = null);
    const r = under?.getBoundingClientRect(), from = document.activeElement;
    at = { x: r ? r.right : e.clientX, y: r ? r.bottom + 6 : e.clientY, over: r ? r.top - 6 : null, right: !!r, items, from, by };
  }
</script>

<script>
  import Icon from "./Icon.svelte";
  let box = $state(), beside = $state(), side = $state.raw(null), items = $derived(typeof at?.items === "function" ? at.items() : at?.items ?? []);
  const M = 8;
  $effect(() => {
    if (!box) return;
    box.showPopover({ source: at.by ?? undefined }); // inside another popover, that one stays open
    const { width, height } = box.getBoundingClientRect();
    box.style.left = Math.max(M, Math.min(at.right ? at.x - width : at.x, innerWidth - width - M)) + "px";
    // Under its button, over it when there is no room, or where the mouse is.
    box.style.top = Math.max(M, at.y + height + M <= innerHeight ? at.y : at.over != null ? at.over - height : innerHeight - height - M) + "px";
    (box.querySelector(".on") ?? box.querySelector("button")).focus();
  });
  $effect(() => { // the list beside one of them
    if (!beside) return;
    beside.showPopover();
    const r = side.by.getBoundingClientRect(), { width, height } = beside.getBoundingClientRect();
    beside.style.left = (r.right + 4 + width + M > innerWidth ? Math.max(M, r.left - width - 4) : r.right + 4) + "px";
    beside.style.top = Math.max(M, Math.min(r.top - M, innerHeight - height - M)) + "px";
    if (side.enter) beside.querySelector("button")?.focus();
  });
  let late;
  const open = (by, list, enter = false) => { clearTimeout(late); if (side?.by !== by || enter) side = { by, list, enter }; };
  // On the way to the list beside, the mouse may cross the next one.
  const point = (e, run) => { const by = e.currentTarget; by.focus({ preventScroll: true }); clearTimeout(late); if (Array.isArray(run)) open(by, run); else if (side && !beside?.contains(by)) late = setTimeout(() => (side = null), 220); };
  function shut() { const from = at?.from; clearTimeout(late); side = null; at = null; from?.focus?.(); }
  function keys(e) {
    const here = beside?.contains(document.activeElement) ? beside : box, all = [...here.querySelectorAll("button")].filter(b => here === beside || !beside?.contains(b)), i = all.indexOf(document.activeElement);
    if (e.key === "ArrowDown") all[(i + 1) % all.length].focus();
    else if (e.key === "ArrowUp") all[(i - 1 + all.length) % all.length].focus();
    else if (e.key === "ArrowRight" && here === box && all[i]?.ariaHasPopup) all[i].click();
    else if (here === beside && ["ArrowLeft", "Escape"].includes(e.key)) { const { by } = side; side = null; by.focus(); }
    else if (e.key === "Escape" || e.key === "Tab") shut();
    else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>

{#snippet rows(list)}
  {#each list as item}
    {#if typeof item === "string"}<h3>{item}</h3>
    {:else if item}
      {@const [label, run, o = {}] = item}{@const more = Array.isArray(run)}
      <button role={o.check == null ? "menuitem" : "menuitemcheckbox"} aria-checked={o.check} aria-haspopup={more ? "menu" : undefined} class:bad={o.bad} class:on={o.on} class:out={o.check === false} class:open={more && side?.list === run} onmouseenter={e => point(e, run)}
        onclick={e => { if (more) return open(e.currentTarget, run, true); if (o.check == null) shut(); run(); }}>{#if o.icon}<Icon name={o.icon} size={17} />{/if}<span>{label}</span>{#if o.key != null}<small>{o.key}</small>{/if}{#if more}<em><Icon name="right" size={14} /></em>{/if}{#if o.check != null}<i>{#if o.check}<Icon name="check" size={13} width={3} />{/if}</i>{/if}</button>
    {:else}<hr>{/if}
  {/each}
{/snippet}

{#if at}
  {#key at}
    <!-- A popover, so that it is above a dialog too. -->
    <div class="menu" bind:this={box} popover="auto" role="menu" tabindex="-1" onkeydown={keys} onscroll={() => (side = null)} ontoggle={e => { if (e.target === box && e.newState === "closed" && at) { side = null; at = null; } }}>
      {@render rows(items)}
      {#if side}{#key side.by}<div class="menu" bind:this={beside} popover="manual" role="menu" tabindex="-1" onmouseenter={() => clearTimeout(late)}>{@render rows(side.list)}</div>{/key}{/if}
    </div>
  {/key}
{/if}

<style>
  .menu { position: fixed; inset: auto; margin: 0; border: 0; padding: 8px; min-width: 200px; max-height: 70vh; overflow: auto; border-radius: 18px; background: var(--raised); color: var(--text); box-shadow: 0 14px 44px #0008; }
  button { width: 100%; min-height: 36px; padding: 0 12px; border-radius: 11px; display: flex; align-items: center; gap: 28px; text-align: left; }
  button:focus, button.open { background: var(--hover); outline: none; } em { display: grid; margin: 0 -4px 0 -14px; } button em :global(svg) { margin: 0; }
  h3 { font-size: 15px; padding: 8px 12px 6px; } button :global(svg) { margin-right: -14px; color: var(--dim); }
  span { flex: 1; } small { color: var(--dim); font-size: 13px; }
  .on span { font-weight: 700; color: var(--marigold-text); }
  .bad { color: var(--red); }
  i { width: 20px; height: 20px; margin-left: -14px; border-radius: 7px; display: grid; place-items: center; background: var(--text); color: var(--panel); flex: none; } i > :global(svg) { margin: 0; color: inherit; } .out i { background: none; box-shadow: inset 0 0 0 2px var(--faint); } .out span { color: var(--dim); }
  hr { border: 0; border-top: 1px solid var(--line); margin: 5px 12px; }
</style>
