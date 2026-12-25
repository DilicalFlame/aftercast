<script>
  // On or off, behind its name; without a name, only the switch.
  let { on, set, label, hidden = false, title, disabled = false } = $props();
</script>

<button role="switch" aria-checked={on} aria-label={label} {title} {disabled} class:wide={!hidden} onclick={e => { e.stopPropagation(); set(!on); }}>{#if !hidden}<span>{label}</span>{/if}<i></i></button>

<style>
  button { display: inline-flex; align-items: center; flex: none; }
  .wide { width: 100%; min-height: 34px; justify-content: space-between; gap: 10px; text-align: left; }
  i { width: 38px; height: 22px; border-radius: 11px; background: var(--hover); position: relative; flex: none; transition: background .12s; }
  i::after { content: ""; position: absolute; left: 3px; top: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--dim); transition: left .12s; }
  [aria-checked="true"] i { background: var(--text); } [aria-checked="true"] i::after { left: 19px; background: var(--page); }
</style>
