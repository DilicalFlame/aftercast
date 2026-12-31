<script>
  // What is wrong, with a way to put it right; `whole`: and all that is fine.
  import Icon from "../ui/Icon.svelte";
  let { all, fix, opening, whole = false } = $props();
</script>

{#each all as c (c.label)}
  {#if c.state === "fail"}
    <div class="bad"><Icon name="warn" size={19} /><div><b>{c.label}</b>{#if c.detail}<p>{c.detail}</p>{/if}</div>{#if c.fix}<button class="btn next" disabled={c.fix.do === "obs" && opening} onclick={() => fix(c)}>{c.fix.say}</button>{/if}</div>
  {:else if whole}
    <div class="one" class:wait={c.state === "wait"}>{#if c.state === "wait"}<i></i>{:else}<Icon name="check" size={16} />{/if}<span>{c.label}</span>{#if c.detail}<small>{c.detail}</small>{/if}</div>
  {/if}
{/each}

<style>
  .bad { flex: none; background: var(--raised); border-radius: 18px; padding: 12px 12px 12px 16px; display: flex; flex-wrap: wrap; align-items: center; gap: 10px 13px; } .bad > :global(svg) { color: var(--marigold-text); flex: none; } .bad div { flex: 1 1 130px; min-width: 0; } .bad b { display: block; }
  p { font-size: 13.5px; color: var(--dim); margin-top: 1px; overflow-wrap: anywhere; } .btn { height: 38px; border-radius: 13px; padding: 0 15px; }
  .one { display: flex; align-items: center; gap: 14px; min-height: 38px; padding: 4px 16px; font-weight: 500; font-size: 16px; } .one > :global(svg) { color: var(--moss-text); flex: none; } .one span { flex: 1; } small { font-size: 14px; color: var(--dim); }
  .wait { color: var(--dim); } i { width: 8px; height: 8px; margin: 0 4px; border-radius: 50%; background: var(--faint); flex: none; }
</style>
