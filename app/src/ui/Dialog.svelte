<script>
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  let { width = 760, label, close, children, plain = false } = $props();
  let me;
  onMount(() => { me.showModal(); return () => me.close(); });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={me} aria-label={label} style:width="{width}px" oncancel={e => { e.preventDefault(); close(); }} onmousedown={e => e.target === me && close()}>
  <div class="in">
    {@render children()}
    {#if !plain}<button class="x" aria-label="Close" onclick={close}><Icon name="close" /></button>{/if}
  </div>
</dialog>

<style>
  dialog { border: 0; padding: 0; border-radius: 28px; background: var(--panel); color: var(--text); max-width: calc(100vw - 48px); max-height: calc(100vh - 32px); box-shadow: 0 24px 70px #0009; }
  dialog::backdrop { background: #0009; }
  .in { position: relative; }
  .x { position: absolute; right: 20px; top: 20px; width: 38px; height: 38px; border-radius: 12px; display: grid; place-items: center; color: var(--dim); }
  .x:hover { background: var(--raised); color: var(--text); }
</style>
