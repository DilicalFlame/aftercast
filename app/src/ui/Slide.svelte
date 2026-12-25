<script>
  // A value slid along: its name, what it is, and the line under them. `ontry` hears every
  // value on the way, `onchange` the one that is kept.
  let { label, value, min = 0, max = 100, step = 1, say = v => v, ontry, onchange, disabled = false, title } = $props();
  let live = $state(null);
  let now = $derived(live ?? value);
</script>

<label {title}>
  <span><i>{label}</i><b>{say(now)}</b></span>
  <input type="range" {min} {max} {step} value={now} {disabled} style:--p="{((now - min) / (max - min)) * 100}%"
    oninput={e => { live = +e.target.value; ontry?.(live); }} onchange={() => { const v = live; live = null; if (v != null) onchange?.(v); }}>
</label>

<style>
  label { display: grid; gap: 1px; }
  span { display: flex; justify-content: space-between; align-items: center; min-height: 28px; } i { font-style: normal; } b { font-weight: 600; font-variant-numeric: tabular-nums; }
  input { appearance: none; width: 100%; height: 22px; margin: 0; background: none; cursor: pointer; }
  input:disabled { opacity: .45; cursor: default; }
  input::-webkit-slider-runnable-track { height: 4px; border-radius: 2px; background: linear-gradient(90deg, var(--text) var(--p), var(--hover) var(--p)); }
  input::-webkit-slider-thumb { appearance: none; width: 16px; height: 16px; margin-top: -6px; border-radius: 50%; background: var(--text); box-shadow: 0 1px 4px #0006; }
</style>
