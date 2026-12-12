<script>
  // The canvas as a design tool has it: zoomed about the pointer, moved about, with rulers
  // in the frame's own pixels. What is on it is the children.
  let { size, children } = $props();
  let cw = $state(0), ch = $state(0), fw = $state(0), fh = $state(0), box = $state();
  let zoom = $state(1), pan = $state([0, 0]);
  let rulers = $state(localStorage.getItem("vrulers") !== "off");

  const fit = () => { zoom = 1; pan = [0, 0]; };
  function about(z, x, y) { // zoomed to `z` with the point (x, y) from the middle staying put
    z = Math.max(0.25, Math.min(8, z));
    const k = z / zoom;
    pan = [x - (x - pan[0]) * k, y - (y - pan[1]) * k]; zoom = z;
  }
  function wheel(e) {
    if (e.target.closest(".burn .cap, .burn .key")) return; // the wheel sizes words
    e.preventDefault();
    const r = box.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) about(zoom * Math.exp(-e.deltaY / 300), e.clientX - r.left - cw / 2, e.clientY - r.top - ch / 2);
    else pan = e.shiftKey ? [pan[0] - e.deltaY, pan[1]] : [pan[0] - e.deltaX, pan[1] - e.deltaY];
  }
  function drag(e) { // the middle button moves the canvas
    if (e.button !== 1) return;
    e.preventDefault(); e.stopPropagation();
    const x = e.clientX - pan[0], y = e.clientY - pan[1];
    const move = ev => (pan = [ev.clientX - x, ev.clientY - y]);
    addEventListener("pointermove", move);
    addEventListener("pointerup", () => removeEventListener("pointermove", move), { once: true });
  }
  // A wheel heard by `onwheel` cannot be stopped from scrolling the page.
  const listen = el => { el.addEventListener("wheel", wheel, { passive: false }); return () => el.removeEventListener("wheel", wheel); };

  // Where the frame begins on the screen, and how many screen pixels one of its own takes.
  let left = $derived(cw / 2 - (fw * zoom) / 2 + pan[0]), top = $derived(ch / 2 - (fh * zoom) / 2 + pan[1]);
  let per = $derived((fw * zoom) / size[0]);
  let step = $derived([10, 25, 50, 100, 200, 500, 1000, 2000].find(s => s * per >= 48) ?? 5000);
  const marks = (from, length) => {
    if (!per) return [];
    const out = [];
    for (let v = Math.ceil(-from / per / step) * step; from + v * per < length; v += step) out.push([v, from + v * per]);
    return out;
  };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="cfit" class:ruled={rulers} bind:this={box} bind:clientWidth={cw} bind:clientHeight={ch} onpointerdowncapture={drag} {@attach listen}>
  <div class="cframe" bind:clientWidth={fw} bind:clientHeight={fh} style:--aspect={size[0] / size[1]} style:--z={zoom} style:translate="{pan[0]}px {pan[1]}px" style:scale={zoom}>
    {@render children()}
  </div>
  {#if rulers}
    <svg class="ruler across" aria-hidden="true">{#each marks(left, cw) as [v, x]}<line x1={x} x2={x} y1="12" y2="18" /><text x={x + 3} y="11">{v}</text>{/each}<line class="edge" x1={left} x2={left + size[0] * per} y1="17.5" y2="17.5" /></svg>
    <svg class="ruler down" aria-hidden="true">{#each marks(top, ch) as [v, y]}<line y1={y} y2={y} x1="12" x2="18" /><text transform="translate(11 {y + 3}) rotate(-90)" text-anchor="end">{v}</text>{/each}<line class="edge" y1={top} y2={top + size[1] * per} x1="17.5" x2="17.5" /></svg>
  {/if}
  <div class="zoombar">
    <button title="Zoom out (Ctrl and the wheel)" aria-label="Zoom out" onclick={() => about(zoom / 1.25, 0, 0)}>−</button>
    <button title="Fit the frame again. The wheel or the middle button moves the canvas." onclick={fit}>{Math.round(zoom * 100)}%</button>
    <button title="Zoom in (Ctrl and the wheel)" aria-label="Zoom in" onclick={() => about(zoom * 1.25, 0, 0)}>+</button>
    <button aria-pressed={rulers} title="Rulers" onclick={() => { rulers = !rulers; localStorage.setItem("vrulers", rulers ? "on" : "off"); }}>Rulers</button>
  </div>
</div>
