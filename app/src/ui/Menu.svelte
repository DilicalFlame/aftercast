<script module>
  // items: [label, run, { key, bad, on, icon, check }], a text for a heading and null for a line
  // between. With `check` it is switched, and the menu stays: `items` is then a function.
  let at = $state.raw(null);
  export function menu(e, items, { under } = {}) {
    e.preventDefault(); e.stopPropagation();
    const r = under?.getBoundingClientRect(), from = document.activeElement;
    at = { x: r ? r.right : e.clientX, y: r ? r.bottom + 6 : e.clientY, right: !!r, items, from };
  }
</script>

<script>
  import Icon from "./Icon.svelte";
  let box = $state(), items = $derived(typeof at?.items === "function" ? at.items() : at?.items ?? []);
  $effect(() => {
    if (!box) return;
    box.showPopover();
    const { width, height } = box.getBoundingClientRect(), m = 8;
    box.style.left = Math.max(m, Math.min(at.right ? at.x - width : at.x, innerWidth - width - m)) + "px";
    box.style.top = Math.max(m, at.y + height + m > innerHeight ? Math.max(m, innerHeight - height - m) : at.y) + "px";
    (box.querySelector(".on") ?? box.querySelector("button")).focus();
  });
  function shut() { const from = at?.from; at = null; from?.focus?.(); }
  function keys(e) {
    const all = [...box.querySelectorAll("button")], i = all.indexOf(document.activeElement);
    if (e.key === "ArrowDown") all[(i + 1) % all.length].focus();
    else if (e.key === "ArrowUp") all[(i - 1 + all.length) % all.length].focus();
    else if (e.key === "Escape" || e.key === "Tab") shut();
    else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>

{#if at}
  {#key at}
    <!-- A popover, so that it is above a dialog too. -->
    <div class="menu" bind:this={box} popover="auto" role="menu" tabindex="-1" onkeydown={keys} ontoggle={e => { if (e.newState === "closed" && at) at = null; }}>
      {#each items as item}
        {#if typeof item === "string"}<h3>{item}</h3>
        {:else if item}
          {@const [label, run, o = {}] = item}
          <button role={o.check == null ? "menuitem" : "menuitemcheckbox"} aria-checked={o.check} class:bad={o.bad} class:on={o.on} class:out={o.check === false} onmouseenter={e => e.currentTarget.focus()} onclick={() => { if (o.check == null) shut(); run(); }}>{#if o.icon}<Icon name={o.icon} size={17} />{/if}<span>{label}</span>{#if o.key != null}<small>{o.key}</small>{/if}{#if o.check != null}<i>{#if o.check}<Icon name="check" size={13} width={3} />{/if}</i>{/if}</button>
        {:else}<hr>{/if}
      {/each}
    </div>
  {/key}
{/if}

<style>
  .menu { position: fixed; inset: auto; margin: 0; border: 0; padding: 8px; min-width: 200px; max-height: 70vh; overflow: auto; border-radius: 18px; background: var(--raised); color: var(--text); box-shadow: 0 14px 44px #0008; }
  button { width: 100%; min-height: 36px; padding: 0 12px; border-radius: 11px; display: flex; align-items: center; gap: 28px; text-align: left; }
  button:focus { background: var(--hover); outline: none; }
  h3 { font-size: 15px; padding: 8px 12px 6px; } button :global(svg) { margin-right: -14px; color: var(--dim); }
  span { flex: 1; } small { color: var(--dim); font-size: 13px; }
  .on span { font-weight: 700; color: var(--marigold-text); }
  .bad { color: var(--red); }
  i { width: 20px; height: 20px; margin-left: -14px; border-radius: 7px; display: grid; place-items: center; background: var(--text); color: var(--panel); flex: none; } i > :global(svg) { margin: 0; color: inherit; } .out i { background: none; box-shadow: inset 0 0 0 2px var(--faint); } .out span { color: var(--dim); }
  hr { border: 0; border-top: 1px solid var(--line); margin: 5px 12px; }
</style>
