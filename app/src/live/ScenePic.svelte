<script>
  // What a scene looks like, small. One that is private, not drawn yet, or black because nothing
  // in it runs until it is on, has its icon instead.
  import Icon from "../ui/Icon.svelte";
  import { L, pics } from "./live.svelte.js";
  let { scene } = $props();
  let lit = $state(false);
  const ICONS = { privacy: "lock", brb: "cup", starting: "play", ending: "flag" };
  let role = $derived(Object.keys(ICONS).find(r => L.v?.scenes[r] === scene));
  function look(e) {
    const c = document.createElement("canvas"); c.width = 32; c.height = 18;
    const x = c.getContext("2d", { willReadFrequently: true }); x.drawImage(e.target, 0, 0, 32, 18);
    lit = x.getImageData(0, 0, 32, 18).data.some((n, i) => i % 4 < 3 && n > 24);
  }
</script>

{#if pics[scene] && role !== "privacy"}<img src={pics[scene]} alt="" draggable="false" class:dark={!lit} onload={look}>{/if}
{#if !lit || role === "privacy"}<Icon name={ICONS[role] ?? "screen"} size={20} />{/if}

<style>
  img { width: 100%; height: 100%; object-fit: cover; display: block; } .dark { position: absolute; width: 1px; height: 1px; visibility: hidden; }
</style>
