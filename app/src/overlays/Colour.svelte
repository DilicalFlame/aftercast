<script>
  // A colour: picked, or typed as #RRGGBB.
  let { label, value, set, title } = $props();
  const typed = t => { const h = t.trim().replace(/^#?/, "#"); if (/^#[0-9a-f]{6}$/i.test(h) && h.toLowerCase() !== value.toLowerCase()) set(h.toUpperCase()); };
</script>

<div {title}><span>{label}</span><input type="color" aria-label={label} {value} onchange={e => set(e.target.value.toUpperCase())}><input class="hex" aria-label="{label}, as a number" spellcheck="false" maxlength="7" value={value.toUpperCase()} onchange={e => { typed(e.target.value); e.target.value = value.toUpperCase(); }} onkeydown={e => e.key === "Enter" && e.target.blur()}></div>

<style>
  div { display: flex; align-items: center; min-height: 34px; gap: 8px; } span { flex: 1; }
  input[type="color"] { appearance: none; width: 24px; height: 24px; padding: 0; border: 0; border-radius: 8px; background: none; cursor: pointer; } input::-webkit-color-swatch-wrapper { padding: 0; } input::-webkit-color-swatch { border: 0; border-radius: 8px; box-shadow: inset 0 0 0 1px var(--line); }
  .hex { width: 74px; border: 0; padding: 4px 0; background: none; font: 600 14.5px var(--ui); color: var(--text); text-align: right; outline: 0; } .hex:focus { box-shadow: 0 2px var(--marigold); }
</style>
