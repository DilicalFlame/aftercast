<script>
  // A number with its name in front: typed, or stepped with the arrow keys (Shift: by ten).
  let { label, value, set, unit = "", step = 1, digits = 0, title, disabled = false } = $props();
  let text = $state(null), shown = $derived(text ?? String(+(+value).toFixed(digits)) + unit);
  function done() { const n = parseFloat(text); text = null; if (Number.isFinite(n) && n !== +(+value).toFixed(digits)) set(n); }
</script>

<label {title}><span>{label}</span><input inputmode="decimal" {disabled} value={shown} onfocus={e => e.target.select()} oninput={e => (text = e.target.value)} onblur={() => text !== null && done()}
  onkeydown={e => {
    if (e.key === "Enter") { if (text !== null) done(); e.target.select(); } else if (e.key === "Escape") { text = null; e.target.blur(); }
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); text = null; set(+(+value).toFixed(digits) + (e.key === "ArrowUp" ? 1 : -1) * step * (e.shiftKey ? 10 : 1)); }
  }}></label>

<style>
  label { display: flex; align-items: center; height: 36px; padding: 0 12px; border-radius: 11px; background: var(--raised); min-width: 0; } label:hover { background: var(--hover); } label:focus-within { outline: 2px solid var(--marigold); }
  span { color: var(--dim); font-size: 13.5px; } input { flex: 1; min-width: 0; width: 0; border: 0; padding: 0; background: none; outline: 0; text-align: right; font: 600 14.5px var(--ui); color: var(--text); font-variant-numeric: tabular-nums; } input:disabled { color: var(--faint); }
</style>
