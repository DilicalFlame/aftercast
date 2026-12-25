<script>
  // A number to drag: held and slid left or right it changes (Shift for finer steps),
  // clicked it is typed, and Alt with a click, or Delete, puts it back where it started.
  // With both ends known it fills to show how far along it is. `ontry` hears every value
  // on the way, `onchange` the one that is kept.
  import { tick } from "svelte";
  let { value, min = -Infinity, max = Infinity, step = 1, unit = "", label = "", title = "", base, disabled = false, plain = false, ontry, onchange } = $props();
  let typing = $state(false), live = $state(null), box = $state();
  let ends = $derived(Number.isFinite(min) && Number.isFinite(max)), shown = $derived(live ?? value);
  const fit = (v, q = step) => +Math.min(max, Math.max(min, Math.round(v / q) * q)).toFixed(4);
  const text = v => String(+v.toFixed(3));
  const keep = v => { live = null; if (v !== value) onchange?.(v); };

  function down(e) {
    if (e.button || disabled || typing) return;
    if (e.altKey && base != null) return keep(fit(base));
    const from = value, per = ends ? (max - min) / 240 : step / 2; // a slide of 240 px goes from end to end
    let x = e.clientX, far = 0, sum = 0;
    const move = ev => {
      far += Math.abs(ev.clientX - x); const d = ev.clientX - x; x = ev.clientX;
      if (far < 4) return;
      sum += d * per * (ev.shiftKey ? 0.1 : 1);
      const v = fit(from + sum, ev.shiftKey ? step / 10 : step);
      if (v !== live) { live = v; ontry?.(v); }
    };
    const stop = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("keydown", esc, true); };
    const up = () => { stop(); if (live == null) return type(); const v = live; live = null; onchange?.(v); }; // the value on its way was only tried: now it is kept
    const esc = ev => { if (ev.key !== "Escape") return; ev.stopPropagation(); stop(); live = null; ontry?.(from); onchange?.(from); }; // back to where it was
    addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("keydown", esc, true);
  }
  async function type() { typing = true; await tick(); box?.select(); }
  function typed(ok) {
    if (!typing) return;
    const v = parseFloat(box.value); typing = false;
    if (ok && Number.isFinite(v)) keep(fit(v, step / 100));
  }
  function keys(e) {
    if (typing || disabled) return;
    const way = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key];
    if (way) keep(fit(value + way * step * (e.shiftKey ? 10 : 1)));
    else if (e.key === "Enter") type();
    else if ((e.key === "Delete" || e.key === "Backspace") && base != null) keep(fit(base));
    else return;
    e.preventDefault(); e.stopPropagation();
  }
</script>

<span class="num" class:plain class:ends class:off={disabled} class:live={live != null} role="spinbutton" tabindex={disabled ? -1 : 0} data-num={label}
  aria-label={label} aria-valuenow={shown} aria-disabled={disabled} title="{title || label}. Drag to change, click to type, Alt click to reset."
  style:--fill={ends ? `${((shown - min) / (max - min)) * 100}%` : null} onpointerdown={down} onkeydown={keys}>
  {#if typing}
    <input bind:this={box} type="text" inputmode="decimal" aria-label={label} value={text(shown)} onblur={() => typed(true)}
      onkeydown={e => { if (e.key === "Enter") typed(true); else if (e.key === "Escape") typed(false); e.stopPropagation(); }}>
  {:else}
    {#if label}<i>{label}</i>{/if}<b>{text(shown)}{unit}</b>
  {/if}
</span>
