<script>
  // The line between two parts, dragged to size one of them. It fills the gap, so that it is easy
  // to get hold of. `way` is 1 when the part grows to the right or down, -1 when to the left or up.
  let { size, label, way = 1, flat = false, style = "" } = $props();
  let held = $state(null); // where the drag began, and the size then
  const at = e => (flat ? e.clientY : e.clientX);
  function down(e) { if (e.button) return; e.currentTarget.setPointerCapture(e.pointerId); held = [at(e), size.now]; }
  const move = e => { if (held) size.now = held[1] + (at(e) - held[0]) * way; };
  function key(e) {
    const d = { [flat ? "ArrowDown" : "ArrowRight"]: 16, [flat ? "ArrowUp" : "ArrowLeft"]: -16 }[e.key];
    if (d) { e.preventDefault(); e.stopPropagation(); size.now += d * way; }
  }
</script>

<!-- A press does not take the focus: the arrows stay the player's. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="edge" class:flat class:held role="separator" tabindex="0" aria-label={label} aria-orientation={flat ? "horizontal" : "vertical"} aria-valuenow={size.now}
  title="Drag to size it. Double click for its first size" {style} onmousedown={e => e.preventDefault()} onpointerdown={down} onpointermove={move}
  onlostpointercapture={() => (held = null)} ondblclick={() => size.reset()} onkeydowncapture={key}></div>

<style>
  .edge { position: absolute; z-index: 6; width: 14px; cursor: ew-resize; touch-action: none; display: grid; place-items: center; outline: none; }
  .edge::before { content: ""; width: 4px; height: 40px; border-radius: 2px; background: var(--hover); transition: height .12s, background .12s; }
  .flat { width: auto; height: 14px; cursor: ns-resize; } .flat::before { width: 40px; height: 4px; transition: width .12s, background .12s; }
  .edge:hover::before, .edge:focus-visible::before, .held::before { background: var(--marigold); height: 72px; } .flat:hover::before, .flat:focus-visible::before, .flat.held::before { height: 4px; width: 72px; }
</style>
