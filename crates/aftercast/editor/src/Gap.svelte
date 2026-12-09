<script>
  // One pause: how long it is, and how long it plays when that differs.
  let { x } = $props();
</script>

<button class="pz" class:alt={x.alt} class:own={x.own} data-gap="{x.g[0]},{x.g[1]}" title="Pause">{x.alt ? x.quiet.toFixed(1) + " → " + x.left.toFixed(1) : x.quiet.toFixed(1)} s</button>
